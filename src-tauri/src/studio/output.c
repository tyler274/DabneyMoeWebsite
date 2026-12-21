// PipeWire owns the stream buffers. All callbacks and copies are serialized by
// the thread loop (no RT_PROCESS); no callback ever waits for a webview frame.
#include <errno.h>
#include <fcntl.h>
#include <linux/videodev2.h>
#include <pipewire/pipewire.h>
#include <spa/param/audio/format-utils.h>
#include <spa/param/video/format-utils.h>
#include <sys/ioctl.h>
#include <unistd.h>

#define WIDTH 1280
#define HEIGHT 720
#define RGBA (WIDTH * HEIGHT * 4)
#define YUYV (WIDTH * HEIGHT * 2)
#define SAMPLES 5760 // 120 ms of mono 48 kHz f32

struct output {
    struct pw_thread_loop *loop;
    struct pw_stream *video, *audio;
    int fd;
    bool failed;
    uint8_t pixels[RGBA];
    uint8_t packed[YUYV];
    float pcm[SAMPLES];
    size_t head, count;
    uint64_t sequence, overruns, underruns;
};

static void audio_process(void *data) {
    struct output *out = data;
    struct pw_buffer *b = pw_stream_dequeue_buffer(out->audio);
    if (!b) return;
    struct spa_data *d = &b->buffer->datas[0];
    uint64_t size = SPA_MIN(b->requested ? b->requested : 1024, d->maxsize / sizeof(float));
    if (!d->data || !size) {
        out->failed = true;
        pw_stream_return_buffer(out->audio, b);
        return;
    }
    // The graph, not the UI or the video producer, clocks the mic. On
    // starvation append silence rather than repeating the last voice block.
    float *dst = d->data;
    size_t n = SPA_MIN(size, out->count);
    for (size_t i = 0; i < n; i++) dst[i] = out->pcm[(out->head + i) % SAMPLES];
    memset(dst + n, 0, (size - n) * sizeof(float));
    out->underruns += size - n;
    out->head = (out->head + n) % SAMPLES;
    out->count -= n;
    d->chunk->offset = 0;
    d->chunk->stride = sizeof(float);
    d->chunk->size = size * sizeof(float);
    b->size = size;
    if (pw_stream_queue_buffer(out->audio, b) < 0) out->failed = true;
}

static void video_process(void *data) {
    struct output *out = data;
    struct pw_buffer *b = pw_stream_dequeue_buffer(out->video);
    if (!b) return;
    struct spa_data *d = &b->buffer->datas[0];
    if (!d->data || d->maxsize < RGBA) {
        out->failed = true;
        pw_stream_return_buffer(out->video, b);
        return;
    }
    memcpy(d->data, out->pixels, RGBA);
    d->chunk->offset = 0;
    d->chunk->stride = WIDTH * 4;
    d->chunk->size = RGBA;
    b->size = 1;
    struct spa_meta_header *h = spa_buffer_find_meta_data(b->buffer, SPA_META_Header, sizeof(*h));
    if (h) {
        h->seq = out->sequence;
        h->pts = pw_stream_get_nsec(out->video);
        h->dts_offset = 0;
        h->flags = 0;
    }
    if (pw_stream_queue_buffer(out->video, b) < 0) out->failed = true;
}

static void video_format(void *data, uint32_t id, const struct spa_pod *param) {
    if (!param || id != SPA_PARAM_Format) return;
    struct output *out = data;
    uint8_t storage[512];
    struct spa_pod_builder builder = SPA_POD_BUILDER_INIT(storage, sizeof(storage));
    const struct spa_pod *params[] = {
        spa_pod_builder_add_object(&builder, SPA_TYPE_OBJECT_ParamBuffers, SPA_PARAM_Buffers,
            SPA_PARAM_BUFFERS_buffers, SPA_POD_CHOICE_RANGE_Int(3, 2, 8),
            SPA_PARAM_BUFFERS_blocks, SPA_POD_Int(1),
            SPA_PARAM_BUFFERS_size, SPA_POD_Int(RGBA),
            SPA_PARAM_BUFFERS_stride, SPA_POD_Int(WIDTH * 4)),
        spa_pod_builder_add_object(&builder, SPA_TYPE_OBJECT_ParamMeta, SPA_PARAM_Meta,
            SPA_PARAM_META_type, SPA_POD_Id(SPA_META_Header),
            SPA_PARAM_META_size, SPA_POD_Int(sizeof(struct spa_meta_header)))
    };
    if (pw_stream_update_params(out->video, params, 2) < 0) out->failed = true;
}

static void state_changed(void *data, enum pw_stream_state old, enum pw_stream_state next, const char *message) {
    (void)old;
    (void)message;
    struct output *out = data;
    if (next == PW_STREAM_STATE_ERROR || next == PW_STREAM_STATE_UNCONNECTED) out->failed = true;
    pw_thread_loop_signal(out->loop, false);
}

static const struct pw_stream_events audio_events = {
    PW_VERSION_STREAM_EVENTS, .state_changed = state_changed, .process = audio_process
};
static const struct pw_stream_events video_events = {
    PW_VERSION_STREAM_EVENTS, .state_changed = state_changed, .process = video_process,
    .param_changed = video_format
};

static bool connect_source(struct output *out, bool audio) {
    const char *name = audio ? "Dabney VTuber Mic" : "Dabney VTuber Camera";
    struct pw_properties *props = pw_properties_new(
        PW_KEY_MEDIA_TYPE, audio ? "Audio" : "Video",
        PW_KEY_MEDIA_CLASS, audio ? "Audio/Source" : "Video/Source",
        PW_KEY_MEDIA_CATEGORY, "Capture", PW_KEY_MEDIA_ROLE, "Communication",
        PW_KEY_NODE_NAME, audio ? "dabney.vtuber.mic" : "dabney.vtuber.camera",
        PW_KEY_NODE_DESCRIPTION, name, PW_KEY_NODE_VIRTUAL, "true",
        PW_KEY_NODE_AUTOCONNECT, "false", PW_KEY_PRIORITY_SESSION, "1", NULL);
    uint8_t storage[1024];
    struct spa_pod_builder builder = SPA_POD_BUILDER_INIT(storage, sizeof(storage));
    const struct spa_pod *format;
    struct pw_stream **stream = audio ? &out->audio : &out->video;
    enum pw_stream_flags flags = PW_STREAM_FLAG_MAP_BUFFERS | PW_STREAM_FLAG_DONT_RECONNECT;
    if (audio) {
        pw_properties_set(props, PW_KEY_NODE_LATENCY, "480/48000");
        pw_properties_set(props, "audio.position", "[ MONO ]");
        pw_properties_set(props, "adapter.auto-port-config", "{ mode = dsp monitor = false position = preserve }");
        format = spa_format_audio_raw_build(&builder, SPA_PARAM_EnumFormat,
            &SPA_AUDIO_INFO_RAW_INIT(.format = SPA_AUDIO_FORMAT_F32_LE, .rate = 48000,
                .channels = 1, .position = { SPA_AUDIO_CHANNEL_MONO }));
    } else {
        flags |= PW_STREAM_FLAG_DRIVER;
        format = spa_format_video_raw_build(&builder, SPA_PARAM_EnumFormat,
            &SPA_VIDEO_INFO_RAW_INIT(.format = SPA_VIDEO_FORMAT_RGBx,
                .size = SPA_RECTANGLE(WIDTH, HEIGHT), .framerate = SPA_FRACTION(30, 1)));
    }
    *stream = pw_stream_new_simple(pw_thread_loop_get_loop(out->loop), name, props,
        audio ? &audio_events : &video_events, out);
    return *stream && pw_stream_connect(*stream, PW_DIRECTION_OUTPUT, PW_ID_ANY, flags, &format, 1) >= 0;
}

// Only invoked for an explicitly selected sysfs virtual device. Verify its
// actual driver and direction again on the opened descriptor before writing.
static int loopback_open(const char *path) {
    int fd = open(path, O_WRONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) return -1;
    struct v4l2_capability cap = {0};
    struct v4l2_format fmt = { .type = V4L2_BUF_TYPE_VIDEO_OUTPUT,
        .fmt.pix = { .width = WIDTH, .height = HEIGHT, .pixelformat = V4L2_PIX_FMT_YUYV,
                     .field = V4L2_FIELD_NONE, .bytesperline = WIDTH * 2, .sizeimage = YUYV } };
    if (ioctl(fd, VIDIOC_QUERYCAP, &cap) == 0 &&
        (!strcmp((char *)cap.driver, "v4l2 loopback") || !strcmp((char *)cap.driver, "v4l2loopback")) &&
        ((cap.capabilities & V4L2_CAP_DEVICE_CAPS ? cap.device_caps : cap.capabilities) & V4L2_CAP_VIDEO_OUTPUT) &&
        ioctl(fd, VIDIOC_S_FMT, &fmt) == 0 && fmt.fmt.pix.width == WIDTH && fmt.fmt.pix.height == HEIGHT &&
        fmt.fmt.pix.pixelformat == V4L2_PIX_FMT_YUYV && fmt.fmt.pix.bytesperline == WIDTH * 2 &&
        fmt.fmt.pix.sizeimage == YUYV) return fd;
    close(fd);
    return -1;
}

static bool loopback_write(struct output *out, const uint8_t *src) {
    uint8_t *dst = out->packed;
    for (size_t i = 0; i < WIDTH * HEIGHT; i += 2, src += 8, dst += 4) {
        int r = src[0] + src[4], g = src[1] + src[5], b = src[2] + src[6];
        // BT.601 studio range, averaged chroma per adjacent pixel pair.
        dst[0] = 16 + ((66 * src[0] + 129 * src[1] + 25 * src[2] + 128) >> 8);
        dst[1] = 128 + ((-38 * r - 74 * g + 112 * b + 256) >> 9);
        dst[2] = 16 + ((66 * src[4] + 129 * src[5] + 25 * src[6] + 128) >> 8);
        dst[3] = 128 + ((112 * r - 94 * g - 18 * b + 256) >> 9);
    }
    ssize_t n = write(out->fd, out->packed, YUYV);
    return n == YUYV || (n < 0 && errno == EAGAIN);
}

static void cleanup(struct output *out) {
    if (out->video) pw_stream_destroy(out->video);
    if (out->audio) pw_stream_destroy(out->audio);
    if (out->loop) pw_thread_loop_destroy(out->loop);
    if (out->fd >= 0) close(out->fd);
    free(out);
}

void studio_close(struct output *out) {
    if (out->loop) pw_thread_loop_stop(out->loop);
    cleanup(out);
}

static bool ready(struct pw_stream *stream) {
    return !stream || pw_stream_get_state(stream, NULL) >= PW_STREAM_STATE_PAUSED;
}

struct output *studio_open(bool video, bool audio, const char *loopback) {
    struct output *out = calloc(1, sizeof(*out));
    if (!out) return NULL;
    out->fd = -1;
    if (loopback && (out->fd = loopback_open(loopback)) < 0) goto fail;
    if (!video && !audio) return out;
    pw_init(NULL, NULL);
    out->loop = pw_thread_loop_new("studio-output", NULL);
    if (!out->loop || (video && !connect_source(out, false)) || (audio && !connect_source(out, true))) goto fail;
    if (pw_thread_loop_start(out->loop) < 0) goto fail;
    pw_thread_loop_lock(out->loop);
    struct timespec deadline;
    pw_thread_loop_get_time(out->loop, &deadline, 2 * SPA_NSEC_PER_SEC);
    while (!out->failed && (!ready(out->video) || !ready(out->audio))) {
        if (pw_thread_loop_timed_wait_full(out->loop, &deadline) < 0) out->failed = true;
    }
    bool success = !out->failed;
    pw_thread_loop_unlock(out->loop);
    if (success) return out;
    pw_thread_loop_stop(out->loop);
fail:
    cleanup(out);
    return NULL;
}

// Native callers serialize open/send/close. At most one latest video frame
// exists in the producer; submitted buffers cannot accumulate in the app.
bool studio_send(struct output *out, bool audio, const uint8_t *data, size_t len) {
    if (!audio && len != RGBA) return false;
    if (audio && (!out->audio || len == 0 || len % 4 || len > SAMPLES * 4)) return false;
    if (!audio && out->fd >= 0 && !loopback_write(out, data)) return false;
    if (!out->loop) return true;
    pw_thread_loop_lock(out->loop);
    if (audio) {
        size_t n = len / 4;
        if (n + out->count > SAMPLES) {
            size_t drop = n + out->count - SAMPLES;
            out->overruns += drop;
            out->head = (out->head + drop) % SAMPLES;
            out->count -= drop;
        }
        size_t start = (out->head + out->count) % SAMPLES;
        size_t first = SPA_MIN(n, SAMPLES - start);
        memcpy(out->pcm + start, data, first * 4);
        memcpy(out->pcm, data + first * 4, (n - first) * 4);
        out->count += n;
    } else if (out->video) {
        memcpy(out->pixels, data, RGBA);
        out->sequence++;
        if (pw_stream_get_state(out->video, NULL) == PW_STREAM_STATE_STREAMING &&
            pw_stream_is_driving(out->video)) pw_stream_trigger_process(out->video);
    }
    bool success = !out->failed;
    pw_thread_loop_unlock(out->loop);
    return success;
}
