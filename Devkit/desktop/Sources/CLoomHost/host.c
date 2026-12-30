#include "loom_host.h"

#if defined(__linux__) && !defined(__ANDROID__)
#include <poll.h>
#include <pthread.h>
#include <stddef.h>
#include <sys/epoll.h>
#include <unistd.h>

int _dispatch_get_main_queue_handle_4CF(void);

static int main_queue_watcher = -1;

static void *watch_main_queue(void *context) {
    struct epoll_event event;
    while (1) {
        if (epoll_wait(main_queue_watcher, &event, 1, -1) > 0) {
            loom_host_signal();
        }
    }
    return context;
}

bool loom_host_watch_main_queue(void) {
    if (main_queue_watcher >= 0) {
        return true;
    }
    int watcher = epoll_create1(EPOLL_CLOEXEC);
    if (watcher < 0) {
        return false;
    }
    struct epoll_event wake = {.events = EPOLLIN | EPOLLET};
    pthread_t thread;
    main_queue_watcher = watcher;
    if (epoll_ctl(watcher, EPOLL_CTL_ADD, _dispatch_get_main_queue_handle_4CF(), &wake) != 0 || pthread_create(&thread, NULL, watch_main_queue, NULL) != 0) {
        main_queue_watcher = -1;
        close(watcher);
        return false;
    }
    pthread_detach(thread);
    return true;
}

bool loom_host_main_queue_waits(void) {
    struct pollfd queue = {.fd = _dispatch_get_main_queue_handle_4CF(), .events = POLLIN};
    return poll(&queue, 1, 0) > 0;
}
#endif

#ifdef _WIN32
#include <windows.h>

HANDLE _dispatch_get_main_queue_handle_4CF(void);
void _dispatch_main_queue_callback_4CF(void *context);

void loom_host_run_main_queue(void) {
    WaitForSingleObject(_dispatch_get_main_queue_handle_4CF(), 0);
    _dispatch_main_queue_callback_4CF(NULL);
}

static PTP_WAIT main_queue_wait;
static void (*main_queue_filled)(void);

static void CALLBACK report_main_queue(PTP_CALLBACK_INSTANCE instance, void *context, PTP_WAIT wait, TP_WAIT_RESULT result) {
    SetEvent(_dispatch_get_main_queue_handle_4CF());
    main_queue_filled();
}

bool loom_host_watch_main_queue(void (*filled)(void)) {
    if (!main_queue_wait) {
        main_queue_filled = filled;
        main_queue_wait = CreateThreadpoolWait(report_main_queue, NULL, NULL);
    }
    return main_queue_wait != NULL;
}

void loom_host_hold_main_queue(bool held) {
    if (!main_queue_wait) {
        return;
    }
    HANDLE queue = _dispatch_get_main_queue_handle_4CF();
    SetThreadpoolWait(main_queue_wait, held ? NULL : queue, NULL);
    if (held) {
        WaitForThreadpoolWaitCallbacks(main_queue_wait, FALSE);
        SetEvent(queue);
    }
}
#endif
