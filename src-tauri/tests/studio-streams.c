// Exercise the production publisher against private, explicitly linked input
// streams, with no session manager or hardware probes. See test-studio-streams.py.
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include "../src/studio/output.c"

struct consumer {
    struct pw_stream *stream;
    bool audio;
    uint64_t received;
    float peak;
    int previous;
};

static void receive(void *data) {
    struct consumer *c = data;
    struct pw_buffer *b;
    while ((b = pw_stream_dequeue_buffer(c->stream))) {
        struct spa_data *d = b->buffer->datas;
        if (d->data && d->chunk->size) {
            uint32_t offset = d->chunk->offset % d->maxsize;
            assert(d->chunk->size <= d->maxsize - offset);
            uint8_t *src = (uint8_t *)d->data + offset;
            if (c->audio) {
                for (size_t i = 0; i < d->chunk->size / sizeof(float); i++) {
                    float sample;
                    memcpy(&sample, src + i * sizeof(float), sizeof(float));
                    assert(isfinite(sample) && fabsf(sample) <= 0.501f);
                    if (fabsf(sample) > c->peak) c->peak = fabsf(sample);
                    if (fabsf(sample) > 0.005f) c->received++;
                }
            } else if (d->chunk->size == RGBA && src[1] == 222 && src[2] == 99) {
                assert(src[0] == src[RGBA - 4]);
                if (src[0] != c->previous) c->received++;
                c->previous = src[0];
            }
        }
        pw_stream_queue_buffer(c->stream, b);
    }
}

static const struct pw_stream_events events = { PW_VERSION_STREAM_EVENTS, .process = receive };

static void listen_fixture(struct pw_loop *loop, struct consumer *c) {
    uint8_t storage[1024];
    struct spa_pod_builder builder = SPA_POD_BUILDER_INIT(storage, sizeof(storage));
    const char *name = c->audio ? "fixture.audio" : "fixture.video";
    struct pw_properties *props = pw_properties_new(
        PW_KEY_NODE_NAME, name, PW_KEY_NODE_AUTOCONNECT, "false",
        PW_KEY_MEDIA_CLASS, c->audio ? "Stream/Input/Audio" : "Stream/Input/Video", NULL);
    const struct spa_pod *format;
    if (c->audio) {
        pw_properties_set(props, "adapter.auto-port-config", "{ mode = dsp monitor = false position = preserve }");
        format = spa_format_audio_raw_build(&builder, SPA_PARAM_EnumFormat,
            &SPA_AUDIO_INFO_RAW_INIT(.format = SPA_AUDIO_FORMAT_F32_LE, .rate = 48000,
                .channels = 1, .position = { SPA_AUDIO_CHANNEL_MONO }));
    } else {
        format = spa_format_video_raw_build(&builder, SPA_PARAM_EnumFormat,
            &SPA_VIDEO_INFO_RAW_INIT(.format = SPA_VIDEO_FORMAT_RGBx,
                .size = SPA_RECTANGLE(WIDTH, HEIGHT), .framerate = SPA_FRACTION(30, 1)));
    }
    c->stream = pw_stream_new_simple(loop, name, props, &events, c);
    assert(c->stream && pw_stream_connect(c->stream, PW_DIRECTION_INPUT, PW_ID_ANY,
        PW_STREAM_FLAG_MAP_BUFFERS, &format, 1) == 0);
}

int main(int argc, char **argv) {
    bool external = argc == 2 && !strcmp(argv[1], "--receive");
    const char *remote = getenv("PIPEWIRE_RUNTIME_DIR");
    assert(remote && strstr(remote, "/studio-private-") && !strcmp(remote, getenv("HOME")));
    struct output *out = NULL;
    uint8_t *pixels = NULL;
    float pcm[480];
    if (external) {
        pw_init(NULL, NULL);
    } else {
        out = studio_open(true, true, NULL);
        assert(out);
        pixels = calloc(1, RGBA);
        assert(pixels);
        assert(!studio_send(out, false, pixels, RGBA - 1));
        assert(!studio_send(out, true, pixels, SAMPLES * 4 + 4));
        for (int i = 0; i < 20; i++) assert(studio_send(out, true, pixels, sizeof(pcm)));
        assert(out->count == SAMPLES && out->overruns == 20 * 480 - SAMPLES);
    }
    struct consumer mic = { .audio = true }, camera = { .previous = -1 };
    struct pw_thread_loop *loop = pw_thread_loop_new("test-receiver", NULL);
    listen_fixture(pw_thread_loop_get_loop(loop), &mic);
    listen_fixture(pw_thread_loop_get_loop(loop), &camera);
    assert(pw_thread_loop_start(loop) == 0);
    if (external) usleep(3500000);
    for (int tick = 0; !external && tick < 360; tick++) {
        for (int i = 0; i < 480; i++) pcm[i] = 0.5f * sinf((i + tick * 480) * 2.f * M_PI * 440.f / 48000.f);
        assert(studio_send(out, true, (uint8_t *)pcm, sizeof(pcm)));
        if (!(tick % 3)) {
            for (int i = 0; i < RGBA; i += 4) {
                pixels[i] = tick / 3;
                pixels[i+1] = 222;
                pixels[i+2] = 99;
                pixels[i+3] = 255;
            }
            assert(studio_send(out, false, pixels, RGBA));
        }
        usleep(10000);
    }
    pw_thread_loop_stop(loop);
    pw_stream_destroy(mic.stream);
    pw_stream_destroy(camera.stream);
    pw_thread_loop_destroy(loop);
    if (out) studio_close(out);
    free(pixels);
    printf("camera: %lu distinct 720p frames; microphone: %lu non-silent samples, peak %.3f\n",
        camera.received, mic.received, mic.peak);
    fflush(stdout);
    return camera.received < 10 || mic.received < 24000 || mic.peak < .49f;
}
