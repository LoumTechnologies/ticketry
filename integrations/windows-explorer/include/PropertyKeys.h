/*
    SPDX-FileCopyrightText: 2026 Grok <grok@x.ai>
    SPDX-License-Identifier: MIT
*/

#pragma once

#include <propkey.h>

// Ticket field → standard Windows Shell property (same mapping as Dolphin/Nautilus).
// Status   → System.Subject
// Assignee → System.Author
// Priority → System.Comment
// Labels   → System.Keywords

inline const PROPERTYKEY *TicketryPropertyKeys()
{
    static const PROPERTYKEY keys[] = {
        PKEY_Subject,
        PKEY_Author,
        PKEY_Comment,
        PKEY_Keywords,
    };
    return keys;
}

inline constexpr UINT kTicketryPropertyCount = 4;