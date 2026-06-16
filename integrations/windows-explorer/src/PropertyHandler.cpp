/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#include "PropertyHandler.h"

#include "CliHelpers.h"
#include "PropertyKeys.h"

#include <PropVariant.h>
#include <strsafe.h>

namespace {

void FreeStoredVariant(PROPVARIANT &variant)
{
    PropVariantClear(&variant);
    variant.vt = VT_EMPTY;
}

} // namespace

TicketryPropertyHandler::TicketryPropertyHandler() = default;

TicketryPropertyHandler::~TicketryPropertyHandler()
{
    ClearProperties();
}

IFACEMETHODIMP TicketryPropertyHandler::QueryInterface(REFIID riid, void **ppv)
{
    if (!ppv) {
        return E_POINTER;
    }
    *ppv = nullptr;

    if (IsEqualIID(riid, IID_IUnknown) || IsEqualIID(riid, IID_IPropertyStore)) {
        *ppv = static_cast<IPropertyStore *>(this);
    } else if (IsEqualIID(riid, IID_IInitializeWithStream)) {
        *ppv = static_cast<IInitializeWithStream *>(this);
    } else if (IsEqualIID(riid, IID_IInitializeWithFile)) {
        *ppv = static_cast<IInitializeWithFile *>(this);
    } else {
        return E_NOINTERFACE;
    }

    AddRef();
    return S_OK;
}

IFACEMETHODIMP_(ULONG) TicketryPropertyHandler::AddRef()
{
    return ++m_refCount;
}

IFACEMETHODIMP_(ULONG) TicketryPropertyHandler::Release()
{
    const ULONG count = --m_refCount;
    if (count == 0) {
        delete this;
    }
    return count;
}

void TicketryPropertyHandler::ClearProperties()
{
    for (auto &entry : m_properties) {
        FreeStoredVariant(entry.second);
    }
    m_properties.clear();
    m_initialized = false;
}

void TicketryPropertyHandler::SetStringProperty(REFPROPERTYKEY key, const std::wstring &value)
{
    PROPVARIANT variant{};
    if (value.empty()) {
        variant.vt = VT_EMPTY;
    } else if (FAILED(InitPropVariantFromString(value.c_str(), &variant))) {
        variant.vt = VT_EMPTY;
    }
    m_properties[key] = variant;
}

HRESULT TicketryPropertyHandler::LoadPropertiesFromFile(LPCWSTR filePath)
{
    if (!filePath) {
        return E_POINTER;
    }

    const std::wstring path(filePath);
    const size_t slash = path.find_last_of(L"\\/");
    const std::wstring filename = (slash == std::wstring::npos) ? path : path.substr(slash + 1);
    if (!ticketry::IsTicketFilename(filename)) {
        return S_OK;
    }

    std::unordered_map<std::wstring, std::wstring> values;
    if (!ticketry::ReadPropertiesFromCli(path, values)) {
        return S_OK;
    }

    ClearProperties();
    SetStringProperty(PKEY_Subject, values[L"status"]);
    SetStringProperty(PKEY_Author, values[L"assignee"]);
    SetStringProperty(PKEY_Comment, values[L"priority"]);
    SetStringProperty(PKEY_Keywords, values[L"labels"]);
    m_initialized = true;
    return S_OK;
}

HRESULT TicketryPropertyHandler::LoadPropertiesFromStream(IStream *stream, LPCWSTR hintFilename)
{
    if (!stream || !hintFilename) {
        return E_POINTER;
    }

    std::unordered_map<std::wstring, std::wstring> values;
    if (!ticketry::ReadPropertiesFromStream(hintFilename, stream, values)) {
        return S_OK;
    }

    ClearProperties();
    SetStringProperty(PKEY_Subject, values[L"status"]);
    SetStringProperty(PKEY_Author, values[L"assignee"]);
    SetStringProperty(PKEY_Comment, values[L"priority"]);
    SetStringProperty(PKEY_Keywords, values[L"labels"]);
    m_initialized = true;
    return S_OK;
}

IFACEMETHODIMP TicketryPropertyHandler::Initialize(IStream *pstream, DWORD grfMode)
{
    if (!pstream) {
        return E_POINTER;
    }
    if (grfMode & STGM_READWRITE) {
        return STG_E_ACCESSDENIED;
    }

    // Explorer passes the filename through the stream's name when available.
    STATSTG stats{};
    if (pstream->Stat(&stats, STATFLAG_DEFAULT) != S_OK || stats.pwcsName == nullptr) {
        return S_OK;
    }

    const HRESULT hr = LoadPropertiesFromStream(pstream, stats.pwcsName);
    CoTaskMemFree(stats.pwcsName);
    return hr;
}

IFACEMETHODIMP TicketryPropertyHandler::Initialize(LPCWSTR pszFilePath, DWORD grfMode)
{
    if (!pszFilePath) {
        return E_POINTER;
    }
    if (grfMode & STGM_READWRITE) {
        return STG_E_ACCESSDENIED;
    }
    return LoadPropertiesFromFile(pszFilePath);
}

IFACEMETHODIMP TicketryPropertyHandler::GetCount(DWORD *pcProps)
{
    if (!pcProps) {
        return E_POINTER;
    }
    *pcProps = m_initialized ? kTicketryPropertyCount : 0;
    return S_OK;
}

IFACEMETHODIMP TicketryPropertyHandler::GetAt(DWORD iProp, PROPERTYKEY *pkey)
{
    if (!pkey) {
        return E_POINTER;
    }
    if (!m_initialized || iProp >= kTicketryPropertyCount) {
        return E_INVALIDARG;
    }
    *pkey = TicketryPropertyKeys()[iProp];
    return S_OK;
}

IFACEMETHODIMP TicketryPropertyHandler::GetValue(REFPROPERTYKEY key, PROPVARIANT *pv)
{
    if (!pv) {
        return E_POINTER;
    }
    PropVariantInit(pv);

    const auto it = m_properties.find(key);
    if (it == m_properties.end()) {
        return TYPE_E_ELEMENTNOTFOUND;
    }

    return PropVariantCopy(pv, &it->second);
}

IFACEMETHODIMP TicketryPropertyHandler::SetValue(REFPROPERTYKEY key, REFPROPVARIANT propvar)
{
    (void)key;
    (void)propvar;
    return STG_E_ACCESSDENIED;
}

IFACEMETHODIMP TicketryPropertyHandler::Commit()
{
    return STG_E_ACCESSDENIED;
}