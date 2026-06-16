/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#pragma once

#include <objidl.h>

#include <string>
#include <unordered_map>

namespace ticketry {

bool IsTicketFilename(const std::wstring &filename);

std::wstring ResolveCliPath();

bool ReadPropertiesFromCli(const std::wstring &filePath,
                           std::unordered_map<std::wstring, std::wstring> &out);

bool ReadPropertiesFromStream(const std::wstring &hintFilename,
                              IStream *stream,
                              std::unordered_map<std::wstring, std::wstring> &out);

} // namespace ticketry