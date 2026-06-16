/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#include "ticketryextractor.h"

#include <KFileMetaData/Properties>
#include <KFileMetaData/Types>

#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QStandardPaths>

using namespace KFileMetaData;

namespace {

const QStringList kTicketSuffixes = {
    QStringLiteral(".task.md"),
    QStringLiteral(".milestone.md"),
    QStringLiteral(".doc.md"),
    QStringLiteral(".decision.md"),
};

bool isTicketFilename(const QString &name)
{
    for (const QString &suffix : kTicketSuffixes) {
        if (name.endsWith(suffix)) {
            return true;
        }
    }
    return false;
}

QString resolveCliPath()
{
    const QByteArray override = qgetenv("TICKETRY_META_CLI");
    if (!override.isEmpty()) {
        const QFileInfo info(QString::fromLocal8Bit(override));
        if (info.isFile() && info.isExecutable()) {
            return info.absoluteFilePath();
        }
        return {};
    }

    QString cli = QStandardPaths::findExecutable(QStringLiteral("ticketry-meta-cli"));
    if (!cli.isEmpty()) {
        return cli;
    }

    const QString home = QStandardPaths::writableLocation(QStandardPaths::HomeLocation);
    const QStringList candidates = {
        home + QStringLiteral("/.cargo/bin/ticketry-meta-cli"),
        home + QStringLiteral("/.local/bin/ticketry-meta-cli"),
        QStringLiteral("/usr/local/bin/ticketry-meta-cli"),
    };

    for (const QString &candidate : candidates) {
        const QFileInfo info(candidate);
        if (info.isFile() && info.isExecutable()) {
            return candidate;
        }
    }

    return {};
}

QJsonObject readMetaFromCli(const QString &path)
{
    const QString cli = resolveCliPath();
    if (cli.isEmpty()) {
        return {};
    }

    QProcess process;
    process.start(cli, {path});
    if (!process.waitForFinished(5000) || process.exitCode() != 0) {
        return {};
    }

    const QJsonDocument doc = QJsonDocument::fromJson(process.readAllStandardOutput());
    if (!doc.isObject()) {
        return {};
    }

    return doc.object();
}

void addStringProperty(ExtractionResult *result, Property::Property property, const QJsonObject &data, const char *key)
{
    const QString value = data.value(QLatin1String(key)).toString();
    if (!value.isEmpty()) {
        result->add(property, value);
    }
}

} // namespace

TicketryExtractor::TicketryExtractor(QObject *parent)
    : ExtractorPlugin(parent)
{
}

QStringList TicketryExtractor::mimetypes() const
{
    return {
        QStringLiteral("text/markdown"),
        QStringLiteral("text/plain"),
        QStringLiteral("text/x-markdown"),
    };
}

void TicketryExtractor::extract(ExtractionResult *result)
{
    const QFileInfo info(result->inputUrl());
    if (!isTicketFilename(info.fileName())) {
        return;
    }

    result->addType(Type::Text);
    if (!(result->inputFlags() & ExtractionResult::ExtractMetaData)) {
        return;
    }

    const QJsonObject data = readMetaFromCli(result->inputUrl());
    if (data.isEmpty()) {
        return;
    }

    // Logical ticket fields → KFileMetaData properties (see README).
    addStringProperty(result, Property::Subject, data, "status");
    addStringProperty(result, Property::Author, data, "assignee");
    addStringProperty(result, Property::Description, data, "priority");
    addStringProperty(result, Property::Keywords, data, "labels");
}

#include "moc_ticketryextractor.cpp"