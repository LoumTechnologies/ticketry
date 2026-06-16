/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#include "ClassFactory.h"

#include "DllModule.h"
#include "GUIDs.h"
#include "PropertyHandler.h"

TicketryClassFactory::TicketryClassFactory() = default;

TicketryClassFactory::~TicketryClassFactory() = default;

IFACEMETHODIMP TicketryClassFactory::QueryInterface(REFIID riid, void **ppv)
{
    if (!ppv) {
        return E_POINTER;
    }
    *ppv = nullptr;

    if (IsEqualIID(riid, IID_IUnknown) || IsEqualIID(riid, IID_IClassFactory)) {
        *ppv = static_cast<IClassFactory *>(this);
        AddRef();
        return S_OK;
    }
    return E_NOINTERFACE;
}

IFACEMETHODIMP_(ULONG) TicketryClassFactory::AddRef()
{
    return ++m_refCount;
}

IFACEMETHODIMP_(ULONG) TicketryClassFactory::Release()
{
    const ULONG count = --m_refCount;
    if (count == 0) {
        delete this;
    }
    return count;
}

IFACEMETHODIMP TicketryClassFactory::CreateInstance(IUnknown *pUnkOuter, REFIID riid, void **ppv)
{
    if (!ppv) {
        return E_POINTER;
    }
    *ppv = nullptr;

    if (pUnkOuter) {
        return CLASS_E_NOAGGREGATION;
    }

    TicketryPropertyHandler *handler = new (std::nothrow) TicketryPropertyHandler();
    if (!handler) {
        return E_OUTOFMEMORY;
    }

    const HRESULT hr = handler->QueryInterface(riid, ppv);
    handler->Release();
    return hr;
}

IFACEMETHODIMP TicketryClassFactory::LockServer(BOOL fLock)
{
    if (fLock) {
        DllAddRef();
    } else {
        DllRelease();
    }
    return S_OK;
}