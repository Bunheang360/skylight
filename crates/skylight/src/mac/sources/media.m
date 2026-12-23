// Tells what is playing, and passes on play, pause and skip.
//
// macOS lets only Apple's own programs ask MediaRemote about the current song.
// This small library is loaded into /usr/bin/perl, which is one of them. It
// writes one line of JSON whenever something changes, reads commands from
// standard input, and ends when that closes. MediaRemote is a private
// framework, so a later macOS may stop this from working.

#import <AppKit/AppKit.h>
#import <dlfcn.h>

typedef void (*GetInfo)(dispatch_queue_t, void (^)(NSDictionary *));
typedef void (*GetPID)(dispatch_queue_t, void (^)(int));
typedef void (*GetPlaying)(dispatch_queue_t, void (^)(Boolean));
typedef Boolean (*Send)(int, NSDictionary *);
typedef void (*SetTime)(double);

static GetInfo getInfo;
static GetPID getPID;
static GetPlaying getPlaying;
static Send sendCommand;
static SetTime setTime;

static NSString *owner(void) {
    Class request = NSClassFromString(@"MRNowPlayingRequest");
    @try {
        id client = [[request valueForKey:@"localNowPlayingPlayerPath"] valueForKey:@"client"];
        NSString *parent = [client valueForKey:@"parentApplicationBundleIdentifier"];
        return parent.length ? parent : nil;
    } @catch (NSException *missing) {
        return nil;
    }
}

static void look(void) {
    static NSString *last, *lastArt, *artTitle;
    dispatch_queue_t queue = dispatch_get_global_queue(QOS_CLASS_UTILITY, 0);
    dispatch_group_t group = dispatch_group_create();
    __block NSDictionary *info = nil;
    __block int pid = 0;
    __block BOOL playing = NO;
    dispatch_group_enter(group);
    getInfo(queue, ^(NSDictionary *found) { info = [found copy]; dispatch_group_leave(group); });
    dispatch_group_enter(group);
    getPID(queue, ^(int found) { pid = found; dispatch_group_leave(group); });
    dispatch_group_enter(group);
    getPlaying(queue, ^(Boolean found) { playing = found; dispatch_group_leave(group); });
    if (dispatch_group_wait(group, dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC)) != 0) return;

    NSMutableDictionary *say = [NSMutableDictionary dictionary];
    id (^field)(NSString *) = ^id(NSString *name) {
        return info[[@"kMRMediaRemoteNowPlayingInfo" stringByAppendingString:name]];
    };
    NSString *title = field(@"Title");
    if (title != nil && pid > 0) {
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
        say[@"pid"] = @(pid);
        // A web page plays in a helper process; name the browser it belongs to.
        say[@"app"] = owner() ?: app.bundleIdentifier ?: app.executableURL.lastPathComponent ?: @"";
        say[@"title"] = title;
        say[@"artist"] = field(@"Artist") ?: @"";
        say[@"length"] = field(@"Duration") ?: @0;
        say[@"position"] = field(@"ElapsedTime") ?: @0;
        NSDate *stamp = field(@"Timestamp");
        say[@"stamp"] = stamp ? @(stamp.timeIntervalSince1970) : @0;
        say[@"playing"] = @(playing);
    }
    NSData *art = title != nil ? field(@"ArtworkData") : nil;
    NSString *artKey = art ? [NSString stringWithFormat:@"%lu-%lu", (unsigned long)art.length, (unsigned long)art.hash] : @"";
    // Some answers leave the picture out. It stays for as long as the song.
    BOOL kept = art == nil && title != nil && [title isEqualToString:artTitle];
    if (kept) artKey = lastArt;
    if (art) artTitle = title;
    say[@"art"] = artKey;
    NSData *json = [NSJSONSerialization dataWithJSONObject:say options:NSJSONWritingSortedKeys error:nil];
    if (json == nil) return;
    NSString *line = [[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding];
    if ([line isEqualToString:last]) return;
    last = line;
    if (art && ![artKey isEqualToString:lastArt]) {
        // The picture goes first, so it is there when the song is told.
        printf("art %s %s\n", artKey.UTF8String, [art base64EncodedStringWithOptions:0].UTF8String);
        lastArt = artKey;
    }
    printf("%s\n", line.UTF8String);
    fflush(stdout);
}

__attribute__((visibility("default"))) void skylight_media(void) {
    @autoreleasepool {
        void *remote = dlopen("/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote", RTLD_NOW);
        if (remote == NULL) return;
        getInfo = (GetInfo)dlsym(remote, "MRMediaRemoteGetNowPlayingInfo");
        getPID = (GetPID)dlsym(remote, "MRMediaRemoteGetNowPlayingApplicationPID");
        getPlaying = (GetPlaying)dlsym(remote, "MRMediaRemoteGetNowPlayingApplicationIsPlaying");
        sendCommand = (Send)dlsym(remote, "MRMediaRemoteSendCommand");
        setTime = (SetTime)dlsym(remote, "MRMediaRemoteSetElapsedTime");
        if (!getInfo || !getPID || !getPlaying || !sendCommand || !setTime) return;

        dispatch_queue_t main = dispatch_queue_create("skylight.media", DISPATCH_QUEUE_SERIAL);
        dispatch_source_t timer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, main);
        dispatch_source_set_timer(timer, DISPATCH_TIME_NOW, 700 * NSEC_PER_MSEC, 100 * NSEC_PER_MSEC);
        dispatch_source_set_event_handler(timer, ^{ @autoreleasepool { look(); } });
        dispatch_resume(timer);

        char line[128];
        while (fgets(line, sizeof line, stdin) != NULL) {
            if (strncmp(line, "toggle", 6) == 0) sendCommand(2, nil);
            else if (strncmp(line, "next", 4) == 0) sendCommand(4, nil);
            else if (strncmp(line, "previous", 8) == 0) sendCommand(5, nil);
            else if (strncmp(line, "seek ", 5) == 0) setTime(atof(line + 5));
            // Say how it went without waiting for the next turn.
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 150 * NSEC_PER_MSEC), main, ^{ @autoreleasepool { look(); } });
        }
        dispatch_source_cancel(timer);
    }
}
