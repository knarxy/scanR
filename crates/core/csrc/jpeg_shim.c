// Thin layer over libjpeg-turbo's scanline API.
//
// libjpeg reports errors through longjmp, which must never cross Rust frames. Every entry point
// therefore sets its own jump target and turns errors into return codes.
#include <setjmp.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <jpeglib.h>

struct shim_error {
    struct jpeg_error_mgr base;
    jmp_buf jump;
    char message[JMSG_LENGTH_MAX];
};

static void on_error(j_common_ptr info)
{
    struct shim_error *err = (struct shim_error *)info->err;
    err->base.format_message(info, err->message);
    longjmp(err->jump, 1);
}

static void on_message(j_common_ptr info)
{
    (void)info; // Warnings about slightly damaged data are not worth printing.
}

static void init_error(struct shim_error *err)
{
    jpeg_std_error(&err->base);
    err->base.error_exit = on_error;
    err->base.output_message = on_message;
    err->message[0] = '\0';
}

struct shim_encoder {
    struct jpeg_compress_struct info;
    struct shim_error err;
    FILE *file;
};

struct shim_encoder *shim_encoder_open(const char *path, uint32_t width, uint32_t height, int components, int quality, int dpi)
{
    struct shim_encoder *volatile enc = calloc(1, sizeof *enc);
    if (!enc)
        return NULL;
    enc->file = fopen(path, "wb");
    if (!enc->file) {
        free(enc);
        return NULL;
    }
    init_error(&enc->err);
    enc->info.err = &enc->err.base;
    if (setjmp(enc->err.jump)) {
        jpeg_destroy_compress(&enc->info);
        fclose(enc->file);
        free(enc);
        return NULL;
    }
    jpeg_create_compress(&enc->info);
    jpeg_stdio_dest(&enc->info, enc->file);
    enc->info.image_width = width;
    enc->info.image_height = height;
    enc->info.input_components = components;
    enc->info.in_color_space = components == 3 ? JCS_RGB : JCS_GRAYSCALE;
    jpeg_set_defaults(&enc->info);
    jpeg_set_quality(&enc->info, quality, TRUE);
    enc->info.density_unit = 1;
    enc->info.X_density = (UINT16)dpi;
    enc->info.Y_density = (UINT16)dpi;
    jpeg_start_compress(&enc->info, TRUE);
    return enc;
}

int shim_encoder_write(struct shim_encoder *enc, const uint8_t *rows, size_t stride, uint32_t count)
{
    if (setjmp(enc->err.jump))
        return -1;
    for (uint32_t i = 0; i < count; i++) {
        JSAMPROW row = (JSAMPROW)(rows + i * stride);
        jpeg_write_scanlines(&enc->info, &row, 1);
    }
    return 0;
}

// Completes the file when `commit` is set. Always releases the encoder.
int shim_encoder_close(struct shim_encoder *enc, int commit)
{
    volatile int result = 0;
    if (setjmp(enc->err.jump))
        result = -1;
    else if (commit)
        jpeg_finish_compress(&enc->info);
    jpeg_destroy_compress(&enc->info);
    if (fclose(enc->file) != 0)
        result = -1;
    free(enc);
    return result;
}

const char *shim_encoder_message(const struct shim_encoder *enc)
{
    return enc->err.message;
}

struct shim_decoder {
    struct jpeg_decompress_struct info;
    struct shim_error err;
    FILE *file;
};

// Opens a JPEG for reading, reduced by `denominator` (1, 2, 4 or 8), optionally as grayscale.
struct shim_decoder *shim_decoder_open(const char *path, int denominator, int gray, uint32_t *width, uint32_t *height, int *components)
{
    struct shim_decoder *volatile dec = calloc(1, sizeof *dec);
    if (!dec)
        return NULL;
    dec->file = fopen(path, "rb");
    if (!dec->file) {
        free(dec);
        return NULL;
    }
    init_error(&dec->err);
    dec->info.err = &dec->err.base;
    if (setjmp(dec->err.jump)) {
        jpeg_destroy_decompress(&dec->info);
        fclose(dec->file);
        free(dec);
        return NULL;
    }
    jpeg_create_decompress(&dec->info);
    jpeg_stdio_src(&dec->info, dec->file);
    jpeg_read_header(&dec->info, TRUE);
    dec->info.scale_num = 1;
    dec->info.scale_denom = (unsigned)denominator;
    if (gray || dec->info.num_components == 1)
        dec->info.out_color_space = JCS_GRAYSCALE;
    else
        dec->info.out_color_space = JCS_RGB;
    jpeg_start_decompress(&dec->info);
    *width = dec->info.output_width;
    *height = dec->info.output_height;
    *components = dec->info.output_components;
    return dec;
}

// Reads one row. Returns 1 for a row, 0 at the end of the image, -1 on errors.
int shim_decoder_read(struct shim_decoder *dec, uint8_t *row)
{
    if (setjmp(dec->err.jump))
        return -1;
    if (dec->info.output_scanline >= dec->info.output_height)
        return 0;
    JSAMPROW rows = row;
    return jpeg_read_scanlines(&dec->info, &rows, 1) == 1 ? 1 : -1;
}

void shim_decoder_close(struct shim_decoder *dec)
{
    if (!setjmp(dec->err.jump))
        jpeg_abort_decompress(&dec->info);
    jpeg_destroy_decompress(&dec->info);
    fclose(dec->file);
    free(dec);
}
