#pragma once

#include <cstddef>
#include <cstdint>

static constexpr uint32_t WP_SHM_MAGIC = 0x57505643u; // "WPVC"
static constexpr uint32_t WP_SHM_VERSION = 1u;
static constexpr uint32_t WP_RING_SLOTS = 3u;
static constexpr uint32_t WP_MAX_WIDTH = 3840u;
static constexpr uint32_t WP_MAX_HEIGHT = 3840u;
static constexpr uint32_t WP_MAX_SLOT_BYTES = 13u * 1024u * 1024u; // 13 MiB (4K UHD NV12 = 12,441,600 bytes)
static constexpr uint32_t WP_PIXFMT_NV12 = 1u;

enum WPStreamState : uint32_t {
    WP_STREAM_IDLE = 0,
    WP_STREAM_INITIALIZING = 1,
    WP_STREAM_STREAMING = 2,
    WP_STREAM_RECONNECTING = 3,
    WP_STREAM_UNAVAILABLE = 4,
    WP_STREAM_ERROR = 5,
    WP_STREAM_TEST_PATTERN = 6,
};

#pragma pack(push, 8)
struct alignas(64) WPShmSlot {
    volatile uint64_t seq;         // Odd = write in progress, Even = stable complete frame
    uint64_t timestamp_100ns;      // Presentation timestamp in 100ns units
    uint32_t width;
    uint32_t height;
    uint32_t stride;               // Packed NV12 stride (== width)
    uint32_t data_size;            // width * height * 3 / 2
    uint32_t pixel_format;         // WP_PIXFMT_NV12
    uint32_t flags;                // Bit 0: valid frame
    uint8_t reserved[24];
    uint8_t data[WP_MAX_SLOT_BYTES];
};

struct alignas(64) WPShmHeader {
    uint32_t magic;                // WP_SHM_MAGIC
    uint32_t version;              // WP_SHM_VERSION
    uint32_t slot_count;           // WP_RING_SLOTS
    uint32_t slot_stride;          // sizeof(WPShmSlot)
    volatile uint64_t write_counter;
    volatile uint32_t active_slot; // 0..WP_RING_SLOTS-1
    volatile uint32_t stream_state;// WPStreamState
    volatile uint32_t target_width;
    volatile uint32_t target_height;
    volatile uint32_t target_fps_num;
    volatile uint32_t target_fps_den;
    volatile uint64_t producer_heartbeat_ms;
    uint8_t reserved[8];
};

struct WPShmRegion {
    WPShmHeader header;
    WPShmSlot slots[WP_RING_SLOTS];
};
#pragma pack(pop)

static_assert(sizeof(WPShmHeader) == 64, "WPShmHeader must be 64 bytes");
static_assert(offsetof(WPShmSlot, data) == 64, "WPShmSlot data must start at byte 64");

inline bool WPValidateSlotGeometry(uint32_t width, uint32_t height, uint32_t stride, uint32_t data_size, uint32_t pixfmt) {
    if (pixfmt != WP_PIXFMT_NV12) return false;
    if (width == 0 || height == 0 || width > WP_MAX_WIDTH || height > WP_MAX_HEIGHT) return false;
    if (static_cast<uint64_t>(width) * static_cast<uint64_t>(height) > 3840ull * 2160ull) return false;
    if ((width & 1u) != 0 || (height & 1u) != 0) return false;
    if (stride < width || stride > 8192u) return false;
    const uint64_t required = static_cast<uint64_t>(stride) * static_cast<uint64_t>(height) * 3ull / 2ull;
    if (required == 0 || required > WP_MAX_SLOT_BYTES) return false;
    if (data_size < required || data_size > WP_MAX_SLOT_BYTES) return false;
    return true;
}
