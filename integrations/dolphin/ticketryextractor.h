/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#ifndef TICKETRYEXTRACTOR_H
#define TICKETRYEXTRACTOR_H

#include <KFileMetaData/ExtractorPlugin>

namespace KFileMetaData
{

class TicketryExtractor : public ExtractorPlugin
{
    Q_OBJECT
    Q_PLUGIN_METADATA(IID kfilemetadata_extractor_iid FILE "ticketryextractor.json")
    Q_INTERFACES(KFileMetaData::ExtractorPlugin)

public:
    explicit TicketryExtractor(QObject *parent = nullptr);

    QStringList mimetypes() const override;
    void extract(ExtractionResult *result) override;
};

} // namespace KFileMetaData

#endif // TICKETRYEXTRACTOR_H