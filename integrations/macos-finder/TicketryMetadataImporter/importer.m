#import <Foundation/Foundation.h>
#import <CoreServices/CoreServices.h>

static BOOL TicketryIsTicketFilename(NSString *name) {
    NSArray<NSString *> *suffixes = @[
        @".task.md",
        @".milestone.md",
        @".doc.md",
        @".decision.md",
    ];
    for (NSString *suffix in suffixes) {
        if ([name hasSuffix:suffix]) {
            return YES;
        }
    }
    return NO;
}

static NSString *TicketryResolveCLIPath(void) {
    NSString *override = NSProcessInfo.processInfo.environment[@"TICKETRY_META_CLI"];
    if (override.length > 0 && [[NSFileManager defaultManager] isExecutableFileAtPath:override]) {
        return override;
    }

    NSArray<NSString *> *candidates = @[
        @"/usr/local/bin/ticketry-meta-cli",
        [NSHomeDirectory() stringByAppendingPathComponent:@".cargo/bin/ticketry-meta-cli"],
        [NSHomeDirectory() stringByAppendingPathComponent:@".local/bin/ticketry-meta-cli"],
    ];

    for (NSString *candidate in candidates) {
        if ([[NSFileManager defaultManager] isExecutableFileAtPath:candidate]) {
            return candidate;
        }
    }
    return nil;
}

static NSDictionary<NSString *, NSString *> *TicketryReadColumns(NSString *path) {
    NSString *cli = TicketryResolveCLIPath();
    if (cli == nil) {
        return nil;
    }

    NSTask *task = [[NSTask alloc] init];
    task.executableURL = [NSURL fileURLWithPath:cli];
    task.arguments = @[path];

    NSPipe *stdoutPipe = [NSPipe pipe];
    task.standardOutput = stdoutPipe;
    task.standardError = [NSPipe pipe];

    NSError *launchError = nil;
    if (![task launchAndReturnError:&launchError]) {
        return nil;
    }
    [task waitUntilExit];
    if (task.terminationStatus != 0) {
        return nil;
    }

    NSData *data = [[stdoutPipe fileHandleForReading] readDataToEndOfFile];
    id json = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![json isKindOfClass:[NSDictionary class]]) {
        return nil;
    }

    NSDictionary *dict = (NSDictionary *)json;
    NSString *(^stringValue)(id) = ^NSString *(id value) {
        if (value == nil || value == [NSNull null]) {
            return @"";
        }
        if ([value isKindOfClass:[NSString class]]) {
            return (NSString *)value;
        }
        return [value description];
    };

    return @{
        @"status": stringValue(dict[@"status"]),
        @"assignee": stringValue(dict[@"assignee"]),
        @"priority": stringValue(dict[@"priority"]),
        @"labels": stringValue(dict[@"labels"]),
    };
}

static void TicketrySetAttribute(CFMutableDictionaryRef attributes, NSString *key, NSString *value) {
    if (value.length == 0) {
        return;
    }
    CFDictionarySetValue(attributes, (__bridge CFStringRef)key, (__bridge CFStringRef)value);
}

Boolean GetMetadataForFile(void *interface,
                           CFMutableDictionaryRef attributes,
                           CFStringRef contentTypeUTI,
                           CFStringRef pathToFile) {
    (void)interface;
    (void)contentTypeUTI;

    NSString *path = (__bridge NSString *)pathToFile;
    NSString *name = [path lastPathComponent];
    if (!TicketryIsTicketFilename(name)) {
        return false;
    }

    NSDictionary<NSString *, NSString *> *columns = TicketryReadColumns(path);
    if (columns == nil) {
        return false;
    }

    TicketrySetAttribute(attributes, @"com_ticketry_status", columns[@"status"]);
    TicketrySetAttribute(attributes, @"com_ticketry_assignee", columns[@"assignee"]);
    TicketrySetAttribute(attributes, @"com_ticketry_priority", columns[@"priority"]);
    TicketrySetAttribute(attributes, @"com_ticketry_labels", columns[@"labels"]);
    return true;
}