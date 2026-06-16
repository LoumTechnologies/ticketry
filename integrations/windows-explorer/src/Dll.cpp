/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#include "ClassFactory.h"
#include "DllModule.h"
#include "GUIDs.h"

#include <guiddef.h>
#include <strsafe.h>

#include <string>

namespace {

HINSTANCE g_hInstance = nullptr;
ULONG g_serverLocks = 0;

std::wstring GuidToString(REFGUID guid)
{
    wchar_t buffer[64];
    StringFromGUID2(guid, buffer, static_cast<int>(std::size(buffer)));
    return std::wstring(buffer);
}

HRESULT RegisterInprocServer(PCWSTR modulePath, REFCLSID clsid, PCWSTR friendlyName)
{
    const std::wstring clsidKey = L"CLSID\\" + GuidToString(clsid);

    HKEY key = nullptr;
    if (RegCreateKeyExW(HKEY_CLASSES_ROOT, clsidKey.c_str(), 0, nullptr, 0, KEY_WRITE, nullptr, &key, nullptr) !=
        ERROR_SUCCESS) {
        return SELFREG_E_CLASS;
    }
    RegSetValueExW(key, nullptr, 0, REG_SZ, reinterpret_cast<const BYTE *>(friendlyName),
                   static_cast<DWORD>((wcslen(friendlyName) + 1) * sizeof(wchar_t)));

    HKEY inproc = nullptr;
    if (RegCreateKeyExW(key, L"InprocServer32", 0, nullptr, 0, KEY_WRITE, nullptr, &inproc, nullptr) != ERROR_SUCCESS) {
        RegCloseKey(key);
        return SELFREG_E_CLASS;
    }

    RegSetValueExW(inproc, nullptr, 0, REG_SZ, reinterpret_cast<const BYTE *>(modulePath),
                   static_cast<DWORD>((wcslen(modulePath) + 1) * sizeof(wchar_t)));
    const wchar_t *threading = L"Apartment";
    RegSetValueExW(inproc, L"ThreadingModel", 0, REG_SZ, reinterpret_cast<const BYTE *>(threading),
                   static_cast<DWORD>((wcslen(threading) + 1) * sizeof(wchar_t)));

    RegCloseKey(inproc);
    RegCloseKey(key);
    return S_OK;
}

HRESULT UnregisterInprocServer(REFCLSID clsid)
{
    const std::wstring clsidKey = L"CLSID\\" + GuidToString(clsid);
    RegDeleteTreeW(HKEY_CLASSES_ROOT, clsidKey.c_str());
    return S_OK;
}

HRESULT RegisterPropertyHandler(REFCLSID clsid, PCWSTR extension)
{
    wchar_t keyPath[256];
    StringCchPrintfW(keyPath, std::size(keyPath), L"%s\\ShellEx\\PropertyHandler", extension);

    HKEY key = nullptr;
    if (RegCreateKeyExW(HKEY_CLASSES_ROOT, keyPath, 0, nullptr, 0, KEY_WRITE, nullptr, &key, nullptr) != ERROR_SUCCESS) {
        return SELFREG_E_CLASS;
    }

    const std::wstring clsidString = GuidToString(clsid);
    RegSetValueExW(key, nullptr, 0, REG_SZ, reinterpret_cast<const BYTE *>(clsidString.c_str()),
                   static_cast<DWORD>((clsidString.size() + 1) * sizeof(wchar_t)));
    RegCloseKey(key);
    return S_OK;
}

HRESULT UnregisterPropertyHandler(PCWSTR extension)
{
    wchar_t keyPath[256];
    StringCchPrintfW(keyPath, std::size(keyPath), L"%s\\ShellEx\\PropertyHandler", extension);
    RegDeleteTreeW(HKEY_CLASSES_ROOT, keyPath);
    return S_OK;
}

} // namespace

STDAPI DllGetClassObject(REFCLSID rclsid, REFIID riid, void **ppv)
{
    if (!ppv) {
        return E_POINTER;
    }
    *ppv = nullptr;

    if (!IsEqualCLSID(rclsid, CLSID_TicketryPropertyHandler)) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }

    TicketryClassFactory *factory = new (std::nothrow) TicketryClassFactory();
    if (!factory) {
        return E_OUTOFMEMORY;
    }

    const HRESULT hr = factory->QueryInterface(riid, ppv);
    factory->Release();
    return hr;
}

STDAPI DllCanUnloadNow()
{
    return (g_serverLocks == 0) ? S_OK : S_FALSE;
}

STDAPI DllRegisterServer()
{
    wchar_t modulePath[MAX_PATH];
    if (GetModuleFileNameW(g_hInstance, modulePath, MAX_PATH) == 0) {
        return HRESULT_FROM_WIN32(GetLastError());
    }

    HRESULT hr = RegisterInprocServer(modulePath, CLSID_TicketryPropertyHandler, L"Ticketry Property Handler");
    if (FAILED(hr)) {
        return hr;
    }

    const wchar_t *extensions[] = {
        L".task.md",
        L".milestone.md",
        L".doc.md",
        L".decision.md",
    };

    for (const wchar_t *extension : extensions) {
        hr = RegisterPropertyHandler(CLSID_TicketryPropertyHandler, extension);
        if (FAILED(hr)) {
            return hr;
        }
    }

    return S_OK;
}

STDAPI DllUnregisterServer()
{
    const wchar_t *extensions[] = {
        L".task.md",
        L".milestone.md",
        L".doc.md",
        L".decision.md",
    };

    for (const wchar_t *extension : extensions) {
        UnregisterPropertyHandler(extension);
    }

    return UnregisterInprocServer(CLSID_TicketryPropertyHandler);
}

BOOL APIENTRY DllMain(HINSTANCE hInstance, DWORD reason, LPVOID)
{
    if (reason == DLL_PROCESS_ATTACH) {
        g_hInstance = hInstance;
        DisableThreadLibraryCalls(hInstance);
    }
    return TRUE;
}

void DllAddRef()
{
    InterlockedIncrement(reinterpret_cast<LONG *>(&g_serverLocks));
}

void DllRelease()
{
    InterlockedDecrement(reinterpret_cast<LONG *>(&g_serverLocks));
}