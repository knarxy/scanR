/* A SANE driver that cleans up when a thread ends, like libxml2 does in the drivers for network scanners. */
#include <pthread.h>
#include <sane/sane.h>
#include <stddef.h>

static void clean_up(void *data) { (void)data; }

SANE_Status sane_cleaner_init(SANE_Int *version, SANE_Auth_Callback authorize)
{
    static pthread_key_t key;
    (void)authorize;
    if (version)
        *version = SANE_VERSION_CODE(1, 0, 0);
    pthread_key_create(&key, clean_up);
    pthread_setspecific(key, &key);
    return SANE_STATUS_GOOD;
}

SANE_Status sane_cleaner_get_devices(const SANE_Device ***list, SANE_Bool local_only)
{
    static const SANE_Device device = {"0", "Example", "Cleaner", "scanner"};
    static const SANE_Device *devices[] = {&device, NULL};
    (void)local_only;
    *list = devices;
    return SANE_STATUS_GOOD;
}

void sane_cleaner_exit(void) {}
