/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#pragma once

#include <PropVarUtil.h>
#include <Shlwapi.h>
#include <propkey.h>
#include <propsys.h>
#include <unknwn.h>

#include <atomic>
#include <unordered_map>

class TicketryPropertyHandler final : public IPropertyStore,
                                      public IInitializeWithStream,
                                      public IInitializeWithFile {
public:
    TicketryPropertyHandler();

    // IUnknown
    IFACEMETHODIMP QueryInterface(REFIID riid, void **ppv) override;
    IFACEMETHODIMP_(ULONG) AddRef() override;
    IFACEMETHODIMP_(ULONG) Release() override;

    // IPropertyStore
    IFACEMETHODIMP GetCount(DWORD *pcProps) override;
    IFACEMETHODIMP GetAt(DWORD iProp, PROPERTYKEY *pkey) override;
    IFACEMETHODIMP GetValue(REFPROPERTYKEY key, PROPVARIANT *pv) override;
    IFACEMETHODIMP SetValue(REFPROPERTYKEY key, REFPROPVARIANT propvar) override;
    IFACEMETHODIMP Commit() override;

    // IInitializeWithStream
    IFACEMETHODIMP Initialize(IStream *pstream, DWORD grfMode) override;

    // IInitializeWithFile
    IFACEMETHODIMP Initialize(LPCWSTR pszFilePath, DWORD grfMode) override;

private:
    ~TicketryPropertyHandler();

    HRESULT LoadPropertiesFromFile(LPCWSTR filePath);
    HRESULT LoadPropertiesFromStream(IStream *stream, LPCWSTR hintFilename);
    void ClearProperties();
    void SetStringProperty(REFPROPERTYKEY key, const std::wstring &value);

    std::atomic<ULONG> m_refCount{1};
    std::unordered_map<PROPERTYKEY, PROPVARIANT, PropertyKeyHash, PropertyKeyEqual> m_properties;
    bool m_initialized{false};
};

struct PropertyKeyHash {
    size_t operator()(const PROPERTYKEY &key) const noexcept
    {
        const auto *bytes = reinterpret_cast<const unsigned char *>(&key);
        size_t hash = 0;
        for (size_t i = 0; i < sizeof(PROPERTYKEY); ++i) {
            hash = (hash * 131u) + bytes[i];
        }
        return hash;
    }
};

struct PropertyKeyEqual {
    bool operator()(const PROPERTYKEY &a, const PROPERTYKEY &b) const noexcept
    {
        return IsEqualPropertyKey(a, b);
    }
};