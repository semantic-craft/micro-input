#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
#include <IOKit/hid/IOHIDDevice.h>
#include <IOKit/hid/IOHIDKeys.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void (*mi_hid_report_cb)(void *context, const uint8_t *data, size_t len);
typedef void (*mi_hid_disconnect_cb)(void *context);

typedef struct mi_hid_device {
    IOHIDDeviceRef device;
    IOOptionBits open_options;
    uint8_t *input_buf;
    CFIndex input_buf_len;
    CFStringRef run_loop_mode;
    CFRunLoopRef run_loop;
    CFRunLoopSourceRef stop_source;
    pthread_t io_thread;
    bool io_thread_started;
    pthread_mutex_t state_lock;
    pthread_cond_t ready_cond;
    bool ready;
    bool shutdown;
    bool disconnected;
    pthread_mutex_t write_lock;
    mi_hid_report_cb on_report;
    mi_hid_disconnect_cb on_disconnect;
    void *cb_context;
} mi_hid_device;

static io_registry_entry_t open_service_from_path(const char *path) {
    if (!path || path[0] == '\0') {
        return MACH_PORT_NULL;
    }
    if (strncmp("DevSrvsID:", path, 10) == 0) {
        char *endptr = NULL;
        unsigned long long entry_id = strtoull(path + 10, &endptr, 10);
        if (endptr && endptr != path + 10 && *endptr == '\0') {
            return IOServiceGetMatchingService(0, IORegistryEntryIDMatching((uint64_t)entry_id));
        }
        return MACH_PORT_NULL;
    }
    return IORegistryEntryFromPath(0, path);
}

static CFIndex max_input_report_length(IOHIDDeviceRef device) {
    CFTypeRef prop = IOHIDDeviceGetProperty(device, CFSTR(kIOHIDMaxInputReportSizeKey));
    int32_t value = 0;
    if (prop && CFGetTypeID(prop) == CFNumberGetTypeID() &&
        CFNumberGetValue((CFNumberRef)prop, kCFNumberSInt32Type, &value) &&
        value > 0 && value <= 65536) {
        return (CFIndex)value;
    }
    return 256;
}

static void hid_input_report_callback(
    void *context,
    IOReturn result,
    void *sender,
    IOHIDReportType report_type,
    uint32_t report_id,
    uint8_t *report,
    CFIndex report_length
) {
    (void)sender;
    (void)report_type;
    (void)report_id;
    mi_hid_device *dev = (mi_hid_device *)context;
    if (!dev || result != kIOReturnSuccess || !report || report_length <= 0) {
        return;
    }
    if (dev->on_report) {
        dev->on_report(dev->cb_context, report, (size_t)report_length);
    }
}

static void hid_removal_callback(void *context, IOReturn result, void *sender) {
    (void)result;
    (void)sender;
    mi_hid_device *dev = (mi_hid_device *)context;
    if (!dev) {
        return;
    }
    pthread_mutex_lock(&dev->state_lock);
    dev->disconnected = true;
    CFRunLoopRef rl = dev->run_loop;
    if (rl) {
        CFRetain(rl);
    }
    pthread_mutex_unlock(&dev->state_lock);

    if (dev->on_disconnect) {
        dev->on_disconnect(dev->cb_context);
    }
    if (rl) {
        CFRunLoopStop(rl);
        CFRelease(rl);
    }
}

static void stop_source_perform(void *info) {
    (void)info;
    CFRunLoopStop(CFRunLoopGetCurrent());
}

static void *hid_io_thread_main(void *arg) {
    mi_hid_device *dev = (mi_hid_device *)arg;
    pthread_setname_np("mi-hid-io");

    CFRunLoopRef rl = CFRunLoopGetCurrent();
    CFRunLoopSourceContext ctx;
    memset(&ctx, 0, sizeof(ctx));
    ctx.version = 0;
    ctx.info = dev;
    ctx.perform = stop_source_perform;
    CFRunLoopSourceRef source = CFRunLoopSourceCreate(kCFAllocatorDefault, 0, &ctx);

    if (source) {
        CFRunLoopAddSource(rl, source, dev->run_loop_mode);
    }
    IOHIDDeviceScheduleWithRunLoop(dev->device, rl, dev->run_loop_mode);

    pthread_mutex_lock(&dev->state_lock);
    dev->run_loop = (CFRunLoopRef)CFRetain(rl);
    if (source) {
        dev->stop_source = (CFRunLoopSourceRef)CFRetain(source);
    }
    dev->ready = true;
    bool should_run = !dev->shutdown && !dev->disconnected;
    pthread_cond_broadcast(&dev->ready_cond);
    pthread_mutex_unlock(&dev->state_lock);

    while (should_run) {
        SInt32 code = CFRunLoopRunInMode(dev->run_loop_mode, 3600.0, false);
        pthread_mutex_lock(&dev->state_lock);
        if (code == kCFRunLoopRunFinished || code == kCFRunLoopRunStopped) {
            should_run = false;
        } else if (code != kCFRunLoopRunTimedOut && code != kCFRunLoopRunHandledSource) {
            dev->disconnected = true;
            should_run = false;
        } else {
            should_run = !dev->shutdown && !dev->disconnected;
        }
        pthread_mutex_unlock(&dev->state_lock);
    }

    IOHIDDeviceRegisterInputReportCallback(
        dev->device, dev->input_buf, dev->input_buf_len, NULL, NULL
    );
    IOHIDDeviceRegisterRemovalCallback(dev->device, NULL, NULL);
    IOHIDDeviceUnscheduleFromRunLoop(dev->device, rl, dev->run_loop_mode);
    if (source) {
        CFRunLoopRemoveSource(rl, source, dev->run_loop_mode);
        CFRelease(source);
    }
    return NULL;
}

mi_hid_device *mi_hid_open(
    const char *path,
    bool exclusive,
    mi_hid_report_cb on_report,
    mi_hid_disconnect_cb on_disconnect,
    void *cb_context,
    int32_t *out_ioreturn
) {
    if (out_ioreturn) {
        *out_ioreturn = 0;
    }
    io_registry_entry_t entry = open_service_from_path(path);
    if (entry == MACH_PORT_NULL) {
        if (out_ioreturn) {
            *out_ioreturn = kIOReturnNoDevice;
        }
        return NULL;
    }

    IOHIDDeviceRef device = IOHIDDeviceCreate(kCFAllocatorDefault, entry);
    IOObjectRelease(entry);
    if (!device) {
        if (out_ioreturn) {
            *out_ioreturn = kIOReturnNoMemory;
        }
        return NULL;
    }

    IOOptionBits options = exclusive ? kIOHIDOptionsTypeSeizeDevice : kIOHIDOptionsTypeNone;
    IOReturn ret = IOHIDDeviceOpen(device, options);
    if (ret != kIOReturnSuccess) {
        if (out_ioreturn) {
            *out_ioreturn = (int32_t)ret;
        }
        CFRelease(device);
        return NULL;
    }

    mi_hid_device *dev = (mi_hid_device *)calloc(1, sizeof(mi_hid_device));
    if (!dev) {
        IOHIDDeviceClose(device, options);
        CFRelease(device);
        return NULL;
    }

    dev->device = device;
    dev->open_options = options;
    dev->input_buf_len = max_input_report_length(device);
    dev->input_buf = (uint8_t *)calloc((size_t)dev->input_buf_len, sizeof(uint8_t));
    dev->on_report = on_report;
    dev->on_disconnect = on_disconnect;
    dev->cb_context = cb_context;

    char mode_name[64];
    snprintf(mode_name, sizeof(mode_name), "MI_HID_%p", (void *)device);
    dev->run_loop_mode = CFStringCreateWithCString(
        kCFAllocatorDefault, mode_name, kCFStringEncodingASCII
    );

    if (!dev->input_buf || !dev->run_loop_mode ||
        pthread_mutex_init(&dev->state_lock, NULL) != 0 ||
        pthread_cond_init(&dev->ready_cond, NULL) != 0 ||
        pthread_mutex_init(&dev->write_lock, NULL) != 0) {
        if (dev->run_loop_mode) {
            CFRelease(dev->run_loop_mode);
        }
        free(dev->input_buf);
        IOHIDDeviceClose(device, options);
        CFRelease(device);
        free(dev);
        return NULL;
    }

    IOHIDDeviceRegisterInputReportCallback(
        dev->device, dev->input_buf, dev->input_buf_len, hid_input_report_callback, dev
    );
    IOHIDDeviceRegisterRemovalCallback(dev->device, hid_removal_callback, dev);

    if (pthread_create(&dev->io_thread, NULL, hid_io_thread_main, dev) != 0) {
        IOHIDDeviceRegisterInputReportCallback(
            dev->device, dev->input_buf, dev->input_buf_len, NULL, NULL
        );
        IOHIDDeviceRegisterRemovalCallback(dev->device, NULL, NULL);
        pthread_mutex_destroy(&dev->write_lock);
        pthread_cond_destroy(&dev->ready_cond);
        pthread_mutex_destroy(&dev->state_lock);
        CFRelease(dev->run_loop_mode);
        free(dev->input_buf);
        IOHIDDeviceClose(device, options);
        CFRelease(device);
        free(dev);
        return NULL;
    }
    dev->io_thread_started = true;

    pthread_mutex_lock(&dev->state_lock);
    while (!dev->ready) {
        pthread_cond_wait(&dev->ready_cond, &dev->state_lock);
    }
    pthread_mutex_unlock(&dev->state_lock);

    return dev;
}

ssize_t mi_hid_write(
    mi_hid_device *dev,
    const uint8_t *data,
    size_t len,
    int32_t *out_ioreturn
) {
    if (out_ioreturn) {
        *out_ioreturn = 0;
    }
    if (!dev || !data || len == 0) {
        return -1;
    }

    pthread_mutex_lock(&dev->write_lock);
    pthread_mutex_lock(&dev->state_lock);
    bool gone = dev->shutdown || dev->disconnected;
    pthread_mutex_unlock(&dev->state_lock);
    if (gone) {
        pthread_mutex_unlock(&dev->write_lock);
        return -2;
    }

    uint8_t report_id = data[0];
    const uint8_t *send_ptr = (report_id == 0) ? (data + 1) : data;
    CFIndex send_len = (report_id == 0) ? (CFIndex)(len - 1) : (CFIndex)len;
    if (send_len <= 0) {
        pthread_mutex_unlock(&dev->write_lock);
        return -1;
    }

    IOReturn res = IOHIDDeviceSetReport(
        dev->device,
        kIOHIDReportTypeOutput,
        (CFIndex)report_id,
        send_ptr,
        send_len
    );
    pthread_mutex_unlock(&dev->write_lock);

    if (res != kIOReturnSuccess) {
        if (out_ioreturn) {
            *out_ioreturn = (int32_t)res;
        }
        return -1;
    }
    return (ssize_t)len;
}

void mi_hid_close(mi_hid_device *dev) {
    if (!dev) {
        return;
    }

    pthread_mutex_lock(&dev->state_lock);
    dev->shutdown = true;
    CFRunLoopRef rl = dev->run_loop;
    if (rl) {
        CFRetain(rl);
    }
    CFRunLoopSourceRef src = dev->stop_source;
    if (src) {
        CFRetain(src);
    }
    pthread_mutex_unlock(&dev->state_lock);

    if (src) {
        CFRunLoopSourceSignal(src);
    }
    if (rl) {
        CFRunLoopWakeUp(rl);
        CFRunLoopStop(rl);
    }
    if (src) {
        CFRelease(src);
    }
    if (rl) {
        CFRelease(rl);
    }

    if (dev->io_thread_started) {
        pthread_join(dev->io_thread, NULL);
        dev->io_thread_started = false;
    }

    pthread_mutex_lock(&dev->write_lock);
    pthread_mutex_lock(&dev->state_lock);
    dev->disconnected = true;
    pthread_mutex_unlock(&dev->state_lock);
    if (dev->device) {
        IOHIDDeviceClose(dev->device, dev->open_options);
    }
    pthread_mutex_unlock(&dev->write_lock);

    if (dev->stop_source) {
        CFRelease(dev->stop_source);
        dev->stop_source = NULL;
    }
    if (dev->run_loop) {
        CFRelease(dev->run_loop);
        dev->run_loop = NULL;
    }
    if (dev->run_loop_mode) {
        CFRelease(dev->run_loop_mode);
        dev->run_loop_mode = NULL;
    }
    if (dev->device) {
        CFRelease(dev->device);
        dev->device = NULL;
    }
    free(dev->input_buf);
    dev->input_buf = NULL;
    pthread_mutex_destroy(&dev->write_lock);
    pthread_cond_destroy(&dev->ready_cond);
    pthread_mutex_destroy(&dev->state_lock);
    free(dev);
}
