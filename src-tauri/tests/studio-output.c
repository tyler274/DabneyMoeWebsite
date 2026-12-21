// Compiled only by scripts/test-vtuber-desktop.py in its private PipeWire graph.
// Exercise the production bridge and inspect actual buffers after negotiation.
#include "../src/studio/output.c"
#include <math.h>
#include <stdio.h>
#include <assert.h>

struct reader {
    struct pw_stream *stream;
    bool video;
    unsigned frames, samples;
    float peak;
};

static void consume(void *data) {
    struct reader *reader = data;
    struct pw_buffer *b;
    while ((b = pw_stream_dequeue_buffer(reader->stream))) {
        struct spa_data *d = &b->buffer->datas[0];
        assert(d->chunk->offset + d->chunk->size <= d->maxsize);
        const uint8_t *ptr = (const uint8_t *)d->data + d->chunk->offset;
        if (reader->video && d->chunk->size == RGBA && ptr[0] == 83 && ptr[1] == 41 && ptr[2] == 17) {
            reader->frames++;
        } else if (!reader->video) {
            const float *pcm = (const float *)ptr;
            for (size_t i = 0; i < d->chunk->size / sizeof(float); ++i) {
                if (fabsf(pcm[i]) > reader->peak) reader->peak = fabsf(pcm[i]);
                reader->samples++;
            }
        }
        pw_stream_queue_buffer(reader->stream, b);
    }
}

static const struct pw_stream_events events = {PW_VERSION_STREAM_EVENTS, .process = consume};

static void receiver(struct pw_loop *loop, struct reader *reader) {
    bool video = reader->video;
    const char *name = video ? "fixture.video" : "fixture.audio";
    struct pw_properties *props = pw_properties_new(
        PW_KEY_MEDIA_CLASS, video ? "Stream/Input/Video" : "Stream/Input/Audio",
        PW_KEY_MEDIA_TYPE, video ? "Video" : "Audio",
        PW_KEY_NODE_NAME, name, PW_KEY_NODE_AUTOCONNECT, "false",
        "adapter.auto-port-config", "{ mode = dsp monitor = false position = preserve }", NULL);
    uint8_t storage[1024];
    struct spa_pod_builder builder = SPA_POD_BUILDER_INIT(storage, sizeof(storage));
    const struct spa_pod *format = video
        ? spa_format_video_raw_build(&builder, SPA_PARAM_EnumFormat,
            &SPA_VIDEO_INFO_RAW_INIT(.format = SPA_VIDEO_FORMAT_RGBx,
                .size = SPA_RECTANGLE(WIDTH, HEIGHT), .framerate = SPA_FRACTION(30, 1)))
        : spa_format_audio_raw_build(&builder, SPA_PARAM_EnumFormat,
            &SPA_AUDIO_INFO_RAW_INIT(.format = SPA_AUDIO_FORMAT_F32_LE, .rate = 48000,
                .channels = 1, .position = { SPA_AUDIO_CHANNEL_MONO }));
    reader->stream = pw_stream_new_simple(loop, name, props, &events, reader);
    assert(reader->stream);
    assert(pw_stream_connect(reader->stream, PW_DIRECTION_INPUT, PW_ID_ANY,
        PW_STREAM_FLAG_MAP_BUFFERS | PW_STREAM_FLAG_DONT_RECONNECT, &format, 1) == 0);
}

int main(void) {
    assert(getenv("STUDIO_TEST_RUNTIME") && getenv("PIPEWIRE_RUNTIME_DIR"));
    assert(!strcmp(getenv("STUDIO_TEST_RUNTIME"), getenv("PIPEWIRE_RUNTIME_DIR")));
    assert(!strcmp(getenv("PIPEWIRE_REMOTE"), "pipewire-0"));
    struct output *out = studio_open(true, true, NULL);
    assert(out);
    static uint8_t pixels[RGBA];
    for (size_t i = 0; i < RGBA; i += 4) {
        pixels[i] = 83; pixels[i + 1] = 41; pixels[i + 2] = 17; pixels[i + 3] = 255;
    }
    float audio[480];
    for (size_t i = 0; i < 480; i++) audio[i] = sinf((float)i * M_PI / 48) * 0.25f;
    assert(!studio_send(out, false, pixels, RGBA - 1));
    assert(!studio_send(out, true, pixels, RGBA));
    for (size_t i = 0; i < 100; i++) assert(studio_send(out, true, (uint8_t *)audio, sizeof(audio)));
    pw_thread_loop_lock(out->loop);
    assert(out->count == SAMPLES && out->overruns == 48000 - SAMPLES);
    pw_thread_loop_unlock(out->loop);
    struct pw_thread_loop *loop = pw_thread_loop_new("fixture", NULL);
    assert(loop);
    struct reader video = {.video = true}, mic = {0};
    receiver(pw_thread_loop_get_loop(loop), &video);
    receiver(pw_thread_loop_get_loop(loop), &mic);
    assert(pw_thread_loop_start(loop) == 0);
    puts("READY"); fflush(stdout);
    for (int i = 0; i < 350; i++) {
        assert(studio_send(out, true, (uint8_t *)audio, sizeof(audio)));
        if (i % 3 == 0) assert(studio_send(out, false, pixels, RGBA));
        usleep(10000);
    }
    pw_thread_loop_stop(loop);
    pw_stream_destroy(video.stream);
    pw_stream_destroy(mic.stream);
    pw_thread_loop_destroy(loop);
    studio_close(out);
    printf("Received %u program frames, %u audio samples, peak %.3f\n", video.frames, mic.samples, mic.peak);
    fflush(stdout);
    assert(video.frames >= 5 && mic.samples >= 24000 && mic.peak >= 0.2f && mic.peak < 0.3f);
    return 0;
}
