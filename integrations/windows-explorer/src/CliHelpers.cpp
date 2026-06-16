/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#include "CliHelpers.h"

#include <ShlObj.h>
#include <Windows.h>

#include <fstream>
#include <sstream>
#include <vector>

namespace ticketry {
namespace {

const wchar_t *kTicketSuffixes[] = {
    L".task.md",
    L".milestone.md",
    L".doc.md",
    L".decision.md",
};

const wchar_t *kCliEnvVar = L"TICKETRY_META_CLI";

bool EndsWithInsensitive(const std::wstring &value, const wchar_t *suffix)
{
    const size_t suffixLen = wcslen(suffix);
    if (value.size() < suffixLen) {
        return false;
    }
    return _wcsicmp(value.c_str() + (value.size() - suffixLen), suffix) == 0;
}

bool FileExistsAndExecutable(const std::wstring &path)
{
    const DWORD attrs = GetFileAttributesW(path.c_str());
    if (attrs == INVALID_FILE_ATTRIBUTES || (attrs & FILE_ATTRIBUTE_DIRECTORY)) {
        return false;
    }
    return true;
}

std::wstring ReadEnvOverride()
{
    wchar_t buffer[MAX_PATH * 4];
    const DWORD len = GetEnvironmentVariableW(kCliEnvVar, buffer, static_cast<DWORD>(std::size(buffer)));
    if (len == 0 || len >= std::size(buffer)) {
        return {};
    }
    return std::wstring(buffer, len);
}

std::wstring ExpandHomePath(const wchar_t *suffix)
{
    wchar_t home[MAX_PATH];
    if (SHGetFolderPathW(nullptr, CSIDL_PROFILE, nullptr, SHGFP_TYPE_CURRENT, home) != S_OK) {
        return {};
    }
    return std::wstring(home) + suffix;
}

std::wstring FindOnPath(const wchar_t *name)
{
    wchar_t buffer[MAX_PATH];
    const DWORD len = SearchPathW(nullptr, name, nullptr, MAX_PATH, buffer, nullptr);
    if (len == 0 || len >= MAX_PATH) {
        return {};
    }
    return std::wstring(buffer, len);
}

std::wstring ExtractJsonStringField(const std::string &json, const char *field)
{
    const std::string needle = std::string("\"") + field + "\":";
    const size_t pos = json.find(needle);
    if (pos == std::string::npos) {
        return {};
    }

    size_t cursor = pos + needle.size();
    while (cursor < json.size() && (json[cursor] == ' ' || json[cursor] == '\t')) {
        ++cursor;
    }
    if (cursor >= json.size() || json[cursor] != '"') {
        return {};
    }
    ++cursor;

    std::string raw;
    bool escaped = false;
    for (; cursor < json.size(); ++cursor) {
        const char ch = json[cursor];
        if (escaped) {
            raw.push_back(ch);
            escaped = false;
            continue;
        }
        if (ch == '\\') {
            escaped = true;
            continue;
        }
        if (ch == '"') {
            break;
        }
        raw.push_back(ch);
    }

    if (raw.empty()) {
        return {};
    }

    const int wideLen = MultiByteToWideChar(CP_UTF8, 0, raw.c_str(), static_cast<int>(raw.size()), nullptr, 0);
    if (wideLen <= 0) {
        return {};
    }
    std::wstring wide(static_cast<size_t>(wideLen), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, raw.c_str(), static_cast<int>(raw.size()), wide.data(), wideLen);
    return wide;
}

bool ParseCliJson(const std::string &json, std::unordered_map<std::wstring, std::wstring> &out)
{
    out[L"status"] = ExtractJsonStringField(json, "status");
    out[L"assignee"] = ExtractJsonStringField(json, "assignee");
    out[L"priority"] = ExtractJsonStringField(json, "priority");
    out[L"labels"] = ExtractJsonStringField(json, "labels");
    return true;
}

bool RunCli(const std::wstring &cliPath, const std::wstring &filePath, std::string &stdoutJson)
{
    SECURITY_ATTRIBUTES sa{};
    sa.nLength = sizeof(sa);
    sa.bInheritHandle = TRUE;

    HANDLE readPipe = nullptr;
    HANDLE writePipe = nullptr;
    if (!CreatePipe(&readPipe, &writePipe, &sa, 0)) {
        return false;
    }
    SetHandleInformation(readPipe, HANDLE_FLAG_INHERIT, 0);

    STARTUPINFOW si{};
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdOutput = writePipe;
    si.hStdError = GetStdHandle(STD_ERROR_HANDLE);
    si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);

    std::wstring command = L"\"" + cliPath + L"\" \"" + filePath + L"\"";

    PROCESS_INFORMATION pi{};
    std::vector<wchar_t> mutableCommand(command.begin(), command.end());
    mutableCommand.push_back(L'\0');

    const BOOL created = CreateProcessW(
        nullptr,
        mutableCommand.data(),
        nullptr,
        nullptr,
        TRUE,
        CREATE_NO_WINDOW,
        nullptr,
        nullptr,
        &si,
        &pi);

    CloseHandle(writePipe);

    if (!created) {
        CloseHandle(readPipe);
        return false;
    }

    char buffer[4096];
    DWORD bytesRead = 0;
    while (ReadFile(readPipe, buffer, sizeof(buffer), &bytesRead, nullptr) && bytesRead > 0) {
        stdoutJson.append(buffer, buffer + bytesRead);
    }

    CloseHandle(readPipe);
    WaitForSingleObject(pi.hProcess, 5000);

    DWORD exitCode = 1;
    GetExitCodeProcess(pi.hProcess, &exitCode);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);

    return exitCode == 0;
}

bool WriteStreamToTempFile(IStream *stream, const std::wstring &hintFilename, std::wstring &tempPath)
{
    wchar_t tempDir[MAX_PATH];
    if (GetTempPathW(MAX_PATH, tempDir) == 0) {
        return false;
    }

    wchar_t tempFile[MAX_PATH];
    if (GetTempFileNameW(tempDir, L"tkr", 0, tempFile) == 0) {
        return false;
    }

    tempPath = tempFile;
    const size_t dot = hintFilename.find_last_of(L'.');
    if (dot != std::wstring::npos) {
        const std::wstring suffix = hintFilename.substr(dot);
        const std::wstring renamed = tempPath + suffix;
        if (MoveFileW(tempPath.c_str(), renamed.c_str())) {
            tempPath = renamed;
        }
    }

    HANDLE file = CreateFileW(
        tempPath.c_str(),
        GENERIC_WRITE,
        0,
        nullptr,
        CREATE_ALWAYS,
        FILE_ATTRIBUTE_TEMPORARY,
        nullptr);
    if (file == INVALID_HANDLE_VALUE) {
        return false;
    }

    STATSTG stats{};
    if (stream->Stat(&stats, STATFLAG_NONAME) != S_OK) {
        CloseHandle(file);
        return false;
    }

    const ULONGLONG size = stats.cbSize.QuadPart;
    std::vector<char> buffer(64 * 1024);
    ULONGLONG remaining = size;

    while (remaining > 0) {
        const ULONG toRead = static_cast<ULONG>(std::min<ULONGLONG>(buffer.size(), remaining));
        ULONG read = 0;
        if (stream->Read(buffer.data(), toRead, &read) != S_OK) {
            CloseHandle(file);
            return false;
        }
        if (read == 0) {
            break;
        }

        DWORD written = 0;
        if (!WriteFile(file, buffer.data(), read, &written, nullptr) || written != read) {
            CloseHandle(file);
            return false;
        }
        remaining -= read;
    }

    CloseHandle(file);
    return true;
}

} // namespace

bool IsTicketFilename(const std::wstring &filename)
{
    for (const wchar_t *suffix : kTicketSuffixes) {
        if (EndsWithInsensitive(filename, suffix)) {
            return true;
        }
    }
    return false;
}

std::wstring ResolveCliPath()
{
    const std::wstring overridePath = ReadEnvOverride();
    if (!overridePath.empty() && FileExistsAndExecutable(overridePath)) {
        return overridePath;
    }

    std::wstring found = FindOnPath(L"ticketry-meta-cli.exe");
    if (!found.empty()) {
        return found;
    }

    found = FindOnPath(L"ticketry-meta-cli");
    if (!found.empty()) {
        return found;
    }

    const wchar_t *candidates[] = {
        L"\\.cargo\\bin\\ticketry-meta-cli.exe",
        L"\\.local\\bin\\ticketry-meta-cli.exe",
    };

    for (const wchar_t *suffix : candidates) {
        const std::wstring candidate = ExpandHomePath(suffix);
        if (!candidate.empty() && FileExistsAndExecutable(candidate)) {
            return candidate;
        }
    }

    return {};
}

bool ReadPropertiesFromCli(const std::wstring &filePath,
                           std::unordered_map<std::wstring, std::wstring> &out)
{
    const std::wstring cli = ResolveCliPath();
    if (cli.empty()) {
        return false;
    }

    std::string stdoutJson;
    if (!RunCli(cli, filePath, stdoutJson)) {
        return false;
    }

    return ParseCliJson(stdoutJson, out);
}

bool ReadPropertiesFromStream(const std::wstring &hintFilename,
                              IStream *stream,
                              std::unordered_map<std::wstring, std::wstring> &out)
{
    if (!IsTicketFilename(hintFilename)) {
        return false;
    }

    std::wstring tempPath;
    if (!WriteStreamToTempFile(stream, hintFilename, tempPath)) {
        return false;
    }

    const bool ok = ReadPropertiesFromCli(tempPath, out);
    DeleteFileW(tempPath.c_str());
    return ok;
}

} // namespace ticketry