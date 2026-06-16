/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#pragma once

#include <unknwn.h>

#include <atomic>

class TicketryClassFactory final : public IClassFactory {
public:
    TicketryClassFactory();

    IFACEMETHODIMP QueryInterface(REFIID riid, void **ppv) override;
    IFACEMETHODIMP_(ULONG) AddRef() override;
    IFACEMETHODIMP_(ULONG) Release() override;
    IFACEMETHODIMP CreateInstance(IUnknown *pUnkOuter, REFIID riid, void **ppv) override;
    IFACEMETHODIMP LockServer(BOOL fLock) override;

private:
    ~TicketryClassFactory();

    std::atomic<ULONG> m_refCount{1};
};