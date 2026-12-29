// Starts the Qt application. This part has to be C++, because the Rust bindings only offer
// QGuiApplication while the KDE desktop style for Qt Quick draws its controls with QWidget styles.
#include <QApplication>
#include <QFile>
#include <QIcon>
#include <QLocale>
#include <QPalette>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QSettings>
#include <QStyleFactory>
#include <QTranslator>
#include <QUrl>

namespace
{
QColor color(const QSettings &scheme, const char *group, const char *key)
{
    const QStringList rgb = scheme.value(QLatin1String(group) + QLatin1Char('/') + QLatin1String(key)).toStringList();
    return rgb.size() < 3 ? QColor() : QColor(rgb[0].toInt(), rgb[1].toInt(), rgb[2].toInt());
}

QPalette paletteFrom(const QString &path)
{
    const QSettings scheme(path, QSettings::IniFormat);
    const QColor window = color(scheme, "Colors:Window", "BackgroundNormal");
    const QColor text = color(scheme, "Colors:Window", "ForegroundNormal");
    const QColor muted = color(scheme, "Colors:Window", "ForegroundInactive");
    QPalette palette(color(scheme, "Colors:Button", "BackgroundNormal"), window);
    palette.setColor(QPalette::WindowText, text);
    palette.setColor(QPalette::Text, color(scheme, "Colors:View", "ForegroundNormal"));
    palette.setColor(QPalette::ButtonText, color(scheme, "Colors:Button", "ForegroundNormal"));
    palette.setColor(QPalette::Base, color(scheme, "Colors:View", "BackgroundNormal"));
    palette.setColor(QPalette::AlternateBase, color(scheme, "Colors:View", "BackgroundAlternate"));
    palette.setColor(QPalette::ToolTipBase, color(scheme, "Colors:Tooltip", "BackgroundNormal"));
    palette.setColor(QPalette::ToolTipText, color(scheme, "Colors:Tooltip", "ForegroundNormal"));
    palette.setColor(QPalette::Highlight, color(scheme, "Colors:Selection", "BackgroundNormal"));
    palette.setColor(QPalette::HighlightedText, color(scheme, "Colors:Selection", "ForegroundNormal"));
    palette.setColor(QPalette::Accent, color(scheme, "Colors:Selection", "BackgroundNormal"));
    palette.setColor(QPalette::Link, color(scheme, "Colors:View", "ForegroundLink"));
    palette.setColor(QPalette::PlaceholderText, muted);
    for (const auto role : {QPalette::WindowText, QPalette::Text, QPalette::ButtonText})
        palette.setColor(QPalette::Disabled, role, color(scheme, "Colors:Window", "ForegroundDisabled"));
    return palette;
}
}

extern "C" int scanr_run_application(int argc, char **argv, const char *version, const char *schemePath)
{
    QApplication app(argc, argv);
    QApplication::setOrganizationName(QStringLiteral("scanR"));
    QApplication::setApplicationName(QStringLiteral("scanR"));
    QApplication::setApplicationVersion(QString::fromUtf8(version));
    QGuiApplication::setDesktopFileName(QStringLiteral("scanr"));
    QApplication::setWindowIcon(QIcon(QStringLiteral(":/scanr/icons/scanr.svg")));

    // scanR brings its own neutral colours and looks the same under every Plasma theme. KDE's libraries
    // and the window decoration read the scheme from this property, plain Qt uses the palette.
    const QString scheme = QFile::decodeName(schemePath);
    if (QStyle *breeze = QStyleFactory::create(QStringLiteral("Breeze")))
        QApplication::setStyle(breeze);
    if (!scheme.isEmpty()) {
        app.setProperty("KDE_COLOR_SCHEME_PATH", scheme);
        QApplication::setPalette(paletteFrom(scheme));
    }
    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE"))
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));

    QTranslator translator;
    if (translator.load(QLocale(), QStringLiteral("scanr"), QStringLiteral("_"), QStringLiteral(":/scanr/i18n")))
        QApplication::installTranslator(&translator);

    QQmlApplicationEngine engine;
    QObject::connect(
        &engine, &QQmlApplicationEngine::objectCreationFailed, &app, [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
    engine.load(QUrl(QStringLiteral("qrc:/scanr/qml/Main.qml")));
    return QApplication::exec();
}
