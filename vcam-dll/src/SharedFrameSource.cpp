#include "SharedFrameSource.h"
#include "guid.h"

#include <algorithm>
#include <atomic>
#include <cstdio>
#include <cstring>

namespace {

void ScaleCopyNv12To2D(
    const uint8_t* src,
    uint32_t srcW,
    uint32_t srcH,
    uint32_t srcStride,
    uint8_t* dstScan0,
    uint32_t dstW,
    uint32_t dstH,
    uint32_t dstPitch
) {
    if (srcW == dstW && srcH == dstH) {
        const uint8_t* srcY = src;
        uint8_t* dstY = dstScan0;
        const uint8_t* srcUV = src + static_cast<size_t>(srcStride) * srcH;
        uint8_t* dstUV = dstScan0 + static_cast<size_t>(dstPitch) * dstH;
        if (srcStride == dstW && dstPitch == dstW) {
            std::memcpy(dstY, srcY, static_cast<size_t>(dstW) * dstH);
            std::memcpy(dstUV, srcUV, static_cast<size_t>(dstW) * (dstH / 2u));
        } else {
            for (uint32_t y = 0; y < dstH; ++y) {
                std::memcpy(dstY + static_cast<size_t>(y) * dstPitch, srcY + static_cast<size_t>(y) * srcStride, dstW);
            }
            for (uint32_t y = 0; y < dstH / 2u; ++y) {
                std::memcpy(dstUV + static_cast<size_t>(y) * dstPitch, srcUV + static_cast<size_t>(y) * srcStride, dstW);
            }
        }
        return;
    }

    const uint8_t* srcY = src;
    uint8_t* dstY = dstScan0;
    const uint8_t* srcUV = src + static_cast<size_t>(srcStride) * srcH;
    uint8_t* dstUV = dstScan0 + static_cast<size_t>(dstPitch) * dstH;

    // Preserve aspect ratio (pillarbox/letterbox with NV12 black) instead of stretching portrait <-> landscape.
    uint32_t fitW = dstW;
    uint32_t fitH = dstH;
    uint32_t offX = 0;
    uint32_t offY = 0;
    const uint64_t lhs = static_cast<uint64_t>(srcW) * dstH;
    const uint64_t rhs = static_cast<uint64_t>(dstW) * srcH;
    if (lhs != rhs) {
        if (lhs > rhs) {
            // Source is wider than destination -> fit width, letterbox vertically
            fitW = dstW;
            fitH = static_cast<uint32_t>((static_cast<uint64_t>(dstW) * srcH) / srcW) & ~1u;
        } else {
            // Source is taller than destination (e.g. 9:16 portrait into 16:9 canvas) -> fit height, pillarbox horizontally
            fitH = dstH;
            fitW = static_cast<uint32_t>((static_cast<uint64_t>(dstH) * srcW) / srcH) & ~1u;
        }
        fitW = (std::max)(2u, (std::min)(fitW & ~1u, dstW));
        fitH = (std::max)(2u, (std::min)(fitH & ~1u, dstH));
        offX = ((dstW - fitW) / 2u) & ~1u;
        offY = ((dstH - fitH) / 2u) & ~1u;

        // Clear destination frame to limited-range NV12 black (Y=16, UV=128)
        for (uint32_t y = 0; y < dstH; ++y) {
            std::memset(dstY + static_cast<size_t>(y) * dstPitch, 16, dstW);
        }
        for (uint32_t y = 0; y < dstH / 2u; ++y) {
            std::memset(dstUV + static_cast<size_t>(y) * dstPitch, 128, dstW);
        }
    }

    // Precompute source column LUTs once per geometry change so 1080p/720p scaling has zero `/` divisions inside the 2D pixel loop.
    static thread_local uint32_t cachedSrcW = 0, cachedFitW = 0;
    static thread_local std::vector<uint32_t> yXlut;
    static thread_local std::vector<uint32_t> uvXlut;
    if (cachedSrcW != srcW || cachedFitW != fitW || yXlut.size() != fitW) {
        cachedSrcW = srcW;
        cachedFitW = fitW;
        yXlut.resize(fitW);
        for (uint32_t x = 0; x < fitW; ++x) {
            yXlut[x] = (x * srcW) / fitW;
        }
        const uint32_t srcCw = srcW / 2u;
        const uint32_t fitCw = fitW / 2u;
        uvXlut.resize(fitCw);
        for (uint32_t x = 0; x < fitCw; ++x) {
            uvXlut[x] = ((x * srcCw) / fitCw) * 2u;
        }
    }

    for (uint32_t y = 0; y < fitH; ++y) {
        const uint32_t sy = (y * srcH) / fitH;
        const uint8_t* row = srcY + static_cast<size_t>(sy) * srcStride;
        uint8_t* outRow = dstY + static_cast<size_t>(offY + y) * dstPitch + offX;
        for (uint32_t x = 0; x < fitW; ++x) {
            outRow[x] = row[yXlut[x]];
        }
    }

    const uint32_t srcChromaH = srcH / 2u;
    const uint32_t fitChromaH = fitH / 2u;
    const uint32_t fitChromaW = fitW / 2u;
    const uint32_t offChromaY = offY / 2u;

    for (uint32_t y = 0; y < fitChromaH; ++y) {
        const uint32_t sy = (y * srcChromaH) / fitChromaH;
        const uint8_t* row = srcUV + static_cast<size_t>(sy) * srcStride;
        uint8_t* outRow = dstUV + static_cast<size_t>(offChromaY + y) * dstPitch + offX;
        for (uint32_t x = 0; x < fitChromaW; ++x) {
            const uint32_t sx = uvXlut[x];
            outRow[x * 2u] = row[sx];
            outRow[x * 2u + 1u] = row[sx + 1u];
        }
    }
}

void FillSolidRectNv12(
    uint8_t* nv12,
    uint32_t w,
    uint32_t h,
    uint32_t rx,
    uint32_t ry,
    uint32_t rw,
    uint32_t rh,
    uint8_t yVal,
    uint8_t uVal,
    uint8_t vVal
) {
    const uint32_t x0 = (std::min)(rx & ~1u, w);
    const uint32_t y0 = (std::min)(ry & ~1u, h);
    const uint32_t x1 = (std::min)((rx + rw) & ~1u, w);
    const uint32_t y1 = (std::min)((ry + rh) & ~1u, h);
    if (x1 <= x0 || y1 <= y0) return;

    for (uint32_t y = y0; y < y1; ++y) {
        std::memset(nv12 + static_cast<size_t>(y) * w + x0, yVal, x1 - x0);
    }

    uint8_t* uv = nv12 + static_cast<size_t>(w) * h;
    for (uint32_t y = y0 / 2u; y < y1 / 2u; ++y) {
        uint8_t* row = uv + static_cast<size_t>(y) * w;
        for (uint32_t x = x0; x < x1; x += 2u) {
            row[x] = uVal;
            row[x + 1u] = vVal;
        }
    }
}

// Compact 5x7 uppercase/ASCII bitmap font for status slates inside FrameServer (no GDI dependency).
const uint8_t* Glyph5x7(char ch) {
    if (ch >= 'a' && ch <= 'z') ch = static_cast<char>(ch - 'a' + 'A');
    struct Entry { char c; uint8_t rows[7]; };
    static constexpr Entry kFont[] = {
        {' ', {0x00,0x00,0x00,0x00,0x00,0x00,0x00}},
        {'A', {0x0E,0x11,0x11,0x1F,0x11,0x11,0x11}},
        {'B', {0x1E,0x11,0x11,0x1E,0x11,0x11,0x1E}},
        {'C', {0x0E,0x11,0x10,0x10,0x10,0x11,0x0E}},
        {'D', {0x1E,0x11,0x11,0x11,0x11,0x11,0x1E}},
        {'E', {0x1F,0x10,0x10,0x1E,0x10,0x10,0x1F}},
        {'F', {0x1F,0x10,0x10,0x1E,0x10,0x10,0x10}},
        {'G', {0x0E,0x11,0x10,0x17,0x11,0x11,0x0F}},
        {'H', {0x11,0x11,0x11,0x1F,0x11,0x11,0x11}},
        {'I', {0x0E,0x04,0x04,0x04,0x04,0x04,0x0E}},
        {'J', {0x07,0x02,0x02,0x02,0x12,0x12,0x0C}},
        {'K', {0x11,0x12,0x14,0x18,0x14,0x12,0x11}},
        {'L', {0x10,0x10,0x10,0x10,0x10,0x10,0x1F}},
        {'M', {0x11,0x1B,0x15,0x15,0x11,0x11,0x11}},
        {'N', {0x11,0x19,0x15,0x13,0x11,0x11,0x11}},
        {'O', {0x0E,0x11,0x11,0x11,0x11,0x11,0x0E}},
        {'P', {0x1E,0x11,0x11,0x1E,0x10,0x10,0x10}},
        {'Q', {0x0E,0x11,0x11,0x11,0x15,0x12,0x0D}},
        {'R', {0x1E,0x11,0x11,0x1E,0x14,0x12,0x11}},
        {'S', {0x0F,0x10,0x10,0x0E,0x01,0x01,0x1E}},
        {'T', {0x1F,0x04,0x04,0x04,0x04,0x04,0x04}},
        {'U', {0x11,0x11,0x11,0x11,0x11,0x11,0x0E}},
        {'V', {0x11,0x11,0x11,0x11,0x11,0x0A,0x04}},
        {'W', {0x11,0x11,0x11,0x15,0x15,0x1B,0x11}},
        {'X', {0x11,0x11,0x0A,0x04,0x0A,0x11,0x11}},
        {'Y', {0x11,0x11,0x0A,0x04,0x04,0x04,0x04}},
        {'Z', {0x1F,0x01,0x02,0x04,0x08,0x10,0x1F}},
        {'.', {0x00,0x00,0x00,0x00,0x00,0x0C,0x0C}},
        {'-', {0x00,0x00,0x00,0x1F,0x00,0x00,0x00}},
        {':', {0x00,0x0C,0x0C,0x00,0x0C,0x0C,0x00}},
    };
    for (const auto& e : kFont) {
        if (e.c == ch) return e.rows;
    }
    return kFont[0].rows;
}

void DrawCenteredTextNv12(
    uint8_t* nv12,
    uint32_t w,
    uint32_t h,
    const char* text,
    uint32_t centerY,
    uint32_t scale,
    uint8_t yVal,
    uint8_t uVal,
    uint8_t vVal
) {
    const size_t len = std::strlen(text);
    if (len == 0) return;
    const uint32_t charW = 6u * scale;
    const uint32_t totalW = static_cast<uint32_t>(len) * charW - scale;
    const uint32_t startX = (w > totalW) ? ((w - totalW) / 2u) : 0u;
    const uint32_t startY = (centerY > (7u * scale) / 2u) ? (centerY - (7u * scale) / 2u) : 0u;

    for (size_t i = 0; i < len; ++i) {
        const uint8_t* glyph = Glyph5x7(text[i]);
        const uint32_t gx = startX + static_cast<uint32_t>(i) * charW;
        for (uint32_t row = 0; row < 7u; ++row) {
            const uint8_t bits = glyph[row];
            for (uint32_t col = 0; col < 5u; ++col) {
                if (bits & (1u << (4u - col))) {
                    FillSolidRectNv12(
                        nv12,
                        w,
                        h,
                        gx + col * scale,
                        startY + row * scale,
                        scale,
                        scale,
                        yVal,
                        uVal,
                        vVal
                    );
                }
            }
        }
    }
}

} // namespace

SharedFrameSource::SharedFrameSource() = default;

SharedFrameSource::~SharedFrameSource() {
    Close();
}

void SharedFrameSource::Close() {
    if (m_region) {
        UnmapViewOfFile(m_region);
        m_region = nullptr;
    }
    if (m_mapping) {
        CloseHandle(m_mapping);
        m_mapping = nullptr;
    }
    if (m_file != INVALID_HANDLE_VALUE) {
        CloseHandle(m_file);
        m_file = INVALID_HANDLE_VALUE;
    }
}

std::wstring SharedFrameSource::DefaultShmPath() const {
    wchar_t progData[MAX_PATH]{};
    const DWORD len = GetEnvironmentVariableW(L"ProgramData", progData, MAX_PATH);
    std::wstring base = (len > 0 && len < MAX_PATH) ? std::wstring(progData) : L"C:\\ProgramData";
    return base + L"\\WindPulse\\shm\\frames.bin";
}

bool SharedFrameSource::TryQueryPipeForShmPath(std::wstring& outPath) {
    // Non-blocking check: only proceed if pipe exists immediately
    if (!WaitNamedPipeW(WINDSPULSE_VCAM_PIPE, 15)) {
        return false;
    }
    HANDLE pipe = CreateFileW(
        WINDSPULSE_VCAM_PIPE,
        GENERIC_READ | GENERIC_WRITE,
        0,
        nullptr,
        OPEN_EXISTING,
        0,
        nullptr
    );
    if (pipe == INVALID_HANDLE_VALUE) {
        return false;
    }

    DWORD mode = PIPE_READMODE_BYTE;
    SetNamedPipeHandleState(pipe, &mode, nullptr, nullptr);

    const char* req = "HELLO\n";
    DWORD written = 0;
    WriteFile(pipe, req, static_cast<DWORD>(std::strlen(req)), &written, nullptr);

    char buf[1024]{};
    DWORD readBytes = 0;
    const BOOL ok = ReadFile(pipe, buf, sizeof(buf) - 1, &readBytes, nullptr);
    CloseHandle(pipe);

    if (!ok || readBytes == 0) {
        return false;
    }
    buf[readBytes] = '\0';
    // Expected line: SHM=<utf8_path>\n
    if (std::strncmp(buf, "SHM=", 4) == 0) {
        std::string utf8Path(buf + 4);
        const auto nl = utf8Path.find_first_of("\r\n");
        if (nl != std::string::npos) {
            utf8Path.resize(nl);
        }
        if (!utf8Path.empty()) {
            int wlen = MultiByteToWideChar(CP_UTF8, 0, utf8Path.c_str(), -1, nullptr, 0);
            if (wlen > 1) {
                std::wstring wide(static_cast<size_t>(wlen - 1), L'\0');
                MultiByteToWideChar(CP_UTF8, 0, utf8Path.c_str(), -1, wide.data(), wlen);
                outPath = std::move(wide);
                return true;
            }
        }
    }
    return false;
}

void SharedFrameSource::NotifyConsumerState(bool active, uint32_t width, uint32_t height, uint32_t fps) {
    if (!WaitNamedPipeW(WINDSPULSE_VCAM_PIPE, 15)) {
        return;
    }
    HANDLE pipe = CreateFileW(
        WINDSPULSE_VCAM_PIPE,
        GENERIC_READ | GENERIC_WRITE,
        0,
        nullptr,
        OPEN_EXISTING,
        0,
        nullptr
    );
    if (pipe == INVALID_HANDLE_VALUE) {
        return;
    }
    char msg[128]{};
    std::snprintf(
        msg,
        sizeof(msg),
        "CONSUMER active=%d width=%u height=%u fps=%u\n",
        active ? 1 : 0,
        width,
        height,
        fps
    );
    DWORD written = 0;
    WriteFile(pipe, msg, static_cast<DWORD>(std::strlen(msg)), &written, nullptr);
    CloseHandle(pipe);
}

bool SharedFrameSource::EnsureMapped() {
    if (m_region) {
        return true;
    }
    const ULONGLONG now = GetTickCount64();
    if (now - m_lastOpenAttemptMs < 500ull) {
        return false;
    }
    m_lastOpenAttemptMs = now;

    std::wstring path;
    if (!TryQueryPipeForShmPath(path)) {
        path = DefaultShmPath();
    }
    m_shmPath = path;

    HANDLE hFile = CreateFileW(
        m_shmPath.c_str(),
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        nullptr,
        OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL,
        nullptr
    );
    if (hFile == INVALID_HANDLE_VALUE) {
        return false;
    }

    LARGE_INTEGER fileSize{};
    if (!GetFileSizeEx(hFile, &fileSize) || static_cast<uint64_t>(fileSize.QuadPart) < sizeof(WPShmRegion)) {
        CloseHandle(hFile);
        return false;
    }

    HANDLE hMap = CreateFileMappingW(
        hFile,
        nullptr,
        PAGE_READONLY,
        0,
        0,
        nullptr
    );
    if (!hMap) {
        CloseHandle(hFile);
        return false;
    }

    const void* view = MapViewOfFile(hMap, FILE_MAP_READ, 0, 0, sizeof(WPShmRegion));
    if (!view) {
        CloseHandle(hMap);
        CloseHandle(hFile);
        return false;
    }

    m_file = hFile;
    m_mapping = hMap;
    m_region = static_cast<const WPShmRegion*>(view);
    return true;
}

uint64_t SharedFrameSource::PeekWriteCounter() {
    if (!EnsureMapped() || !m_region) {
        return 0;
    }
    const WPShmHeader& hdr = m_region->header;
    if (hdr.magic != WP_SHM_MAGIC || hdr.version != WP_SHM_VERSION || hdr.slot_count != WP_RING_SLOTS) {
        return 0;
    }
    std::atomic_thread_fence(std::memory_order_acquire);
    return hdr.write_counter;
}

bool SharedFrameSource::PeekTargetSize(uint32_t& outWidth, uint32_t& outHeight) {
    outWidth = 0;
    outHeight = 0;
    if (!EnsureMapped() || !m_region) {
        return false;
    }
    const WPShmHeader& hdr = m_region->header;
    if (hdr.magic != WP_SHM_MAGIC || hdr.version != WP_SHM_VERSION || hdr.slot_count != WP_RING_SLOTS) {
        return false;
    }
    std::atomic_thread_fence(std::memory_order_acquire);
    const ULONGLONG nowMs = GetTickCount64();
    const uint64_t hb = hdr.producer_heartbeat_ms;
    if (hb == 0 || (nowMs > hb && (nowMs - hb) > 4000ull)) {
        return false;
    }
    if (hdr.stream_state != WP_STREAM_STREAMING
        && hdr.stream_state != WP_STREAM_INITIALIZING
        && hdr.stream_state != WP_STREAM_TEST_PATTERN) {
        return false;
    }
    if (hdr.target_width == 0 || hdr.target_height == 0) {
        return false;
    }
    outWidth = hdr.target_width;
    outHeight = hdr.target_height;
    return true;
}

bool SharedFrameSource::TryCopyLatestSlotTo2D(
    uint32_t targetWidth,
    uint32_t targetHeight,
    uint8_t* dstScan0,
    uint32_t dstPitch,
    uint32_t& outState
) {
    outState = WP_STREAM_IDLE;
    if (!EnsureMapped() || !m_region || dstPitch < targetWidth) {
        return false;
    }

    const WPShmHeader& hdr = m_region->header;
    if (hdr.magic != WP_SHM_MAGIC || hdr.version != WP_SHM_VERSION || hdr.slot_count != WP_RING_SLOTS) {
        Close();
        return false;
    }

    std::atomic_thread_fence(std::memory_order_acquire);
    outState = hdr.stream_state;
    const uint64_t writeCounter = hdr.write_counter;

    // Check producer heartbeat (stale > 3000ms means producer paused/crashed)
    const ULONGLONG nowMs = GetTickCount64();
    const uint64_t hb = hdr.producer_heartbeat_ms;
    if (hb == 0 || (nowMs > hb && (nowMs - hb) > 3000ull)) {
        outState = WP_STREAM_UNAVAILABLE;
        return false;
    }

    if (outState != WP_STREAM_STREAMING && outState != WP_STREAM_TEST_PATTERN) {
        return false;
    }

    const uint32_t startIdx = hdr.active_slot % WP_RING_SLOTS;
    for (uint32_t attempt = 0; attempt < WP_RING_SLOTS; ++attempt) {
        const uint32_t idx = (startIdx + WP_RING_SLOTS - attempt) % WP_RING_SLOTS;
        const WPShmSlot& slot = m_region->slots[idx];

        const uint64_t seq1 = slot.seq;
        std::atomic_thread_fence(std::memory_order_acquire);
        if ((seq1 & 1ull) != 0 || (slot.flags & 1u) == 0) {
            continue;
        }

        const uint32_t w = slot.width;
        const uint32_t h = slot.height;
        const uint32_t stride = slot.stride;
        const uint32_t dataSize = slot.data_size;
        const uint32_t pixfmt = slot.pixel_format;

        if (!WPValidateSlotGeometry(w, h, stride, dataSize, pixfmt)) {
            continue;
        }

        ScaleCopyNv12To2D(slot.data, w, h, stride, dstScan0, targetWidth, targetHeight, dstPitch);
        std::atomic_thread_fence(std::memory_order_acquire);
        const uint64_t seq2 = slot.seq;
        if (seq1 == seq2) {
            m_lastWriteCounter = writeCounter;
            return true;
        }
    }

    return false;
}

void SharedFrameSource::GenerateColorBarsNv12(uint32_t width, uint32_t height, uint64_t frameIndex, uint8_t* outNv12) {
    // SMPTE-like 7 color bars in BT.601 limited-range NV12
    struct Bar { uint8_t y, u, v; };
    static constexpr Bar bars[7] = {
        { 180, 128, 128 }, // White/Gray
        { 162,  44, 142 }, // Yellow
        { 131, 156,  44 }, // Cyan
        { 112,  72,  58 }, // Green
        {  84, 184, 198 }, // Magenta
        {  65, 100, 212 }, // Red
        {  35, 212, 114 }, // Blue
    };

    const uint32_t barW = (width / 7u) & ~1u;
    for (uint32_t i = 0; i < 7u; ++i) {
        const uint32_t x = i * barW;
        const uint32_t rw = (i == 6u) ? (width - x) : barW;
        FillSolidRectNv12(outNv12, width, height, x, 0, rw, height, bars[i].y, bars[i].u, bars[i].v);
    }

    // Moving high-contrast indicator block so consumer can verify live 30/60 FPS motion
    const uint32_t boxSize = (std::max)(32u, (height / 10u) & ~1u);
    const uint32_t travel = (width > boxSize) ? (width - boxSize) : 1u;
    const uint32_t bx = static_cast<uint32_t>((frameIndex * 8ull) % travel) & ~1u;
    const uint32_t by = (height / 2u - boxSize / 2u) & ~1u;
    FillSolidRectNv12(outNv12, width, height, bx, by, boxSize, boxSize, 235, 128, 128);
}

void SharedFrameSource::GenerateUnavailableSlateNv12(
    uint32_t width,
    uint32_t height,
    uint64_t frameIndex,
    uint32_t streamState,
    uint8_t* outNv12
) {
    // Deep studio slate background
    const uint32_t ySize = width * height;
    std::memset(outNv12, 18, ySize);
    std::memset(outNv12 + ySize, 128, ySize / 2u);

    // Subtle top and bottom studio framing rules
    const uint32_t ruleY1 = (height / 14u) & ~1u;
    const uint32_t ruleY2 = (height - ruleY1) & ~1u;
    FillSolidRectNv12(outNv12, width, height, (width / 10u) & ~1u, ruleY1, (width * 4u / 5u) & ~1u, 2u, 42, 134, 122);
    FillSolidRectNv12(outNv12, width, height, (width / 10u) & ~1u, ruleY2, (width * 4u / 5u) & ~1u, 2u, 42, 134, 122);

    // Outer double-border card
    const uint32_t cardW = ((width * 4u) / 5u) & ~1u;
    const uint32_t cardH = ((height * 46u) / 100u) & ~1u;
    const uint32_t cardX = ((width - cardW) / 2u) & ~1u;
    const uint32_t cardY = ((height - cardH) / 2u) & ~1u;

    const bool reconnecting = (streamState == WP_STREAM_RECONNECTING || streamState == WP_STREAM_UNAVAILABLE);
    const bool initializing = (streamState == WP_STREAM_INITIALIZING);
    const bool paused = (streamState == WP_STREAM_IDLE);

    // Accent colors (NV12 BT.601): Amber (reconnecting), Indigo-Teal (paused/ready), Cyan (connecting)
    const uint8_t rimY = reconnecting ? 128 : (initializing ? 92 : 68);
    const uint8_t rimU = reconnecting ? 84  : (initializing ? 168 : 152);
    const uint8_t rimV = reconnecting ? 168 : (initializing ? 96  : 108);

    FillSolidRectNv12(outNv12, width, height, cardX, cardY, cardW, cardH, rimY, rimU, rimV);
    FillSolidRectNv12(outNv12, width, height, cardX + 2u, cardY + 2u, cardW - 4u, cardH - 4u, 26, 130, 126);

    // Top header accent band inside card
    const uint32_t pillW = (std::min)(cardW - 32u, (width * 36u / 100u)) & ~1u;
    const uint32_t pillH = (width >= 960u) ? 28u : 18u;
    const uint32_t pillX = ((width - pillW) / 2u) & ~1u;
    const uint32_t pillY = (cardY + 18u) & ~1u;
    const uint8_t pillYCol = reconnecting ? 155 : 64;
    const uint8_t pillUCol = reconnecting ? 78  : 162;
    const uint8_t pillVCol = reconnecting ? 174 : 96;
    FillSolidRectNv12(outNv12, width, height, pillX, pillY, pillW, pillH, pillYCol, pillUCol, pillVCol);

    const uint32_t titleScale = (width >= 1280u) ? 4u : 2u;
    const uint32_t subScale = (width >= 960u) ? 2u : 1u;
    const uint32_t badgeScale = (width >= 960u) ? 2u : 1u;

    if (reconnecting) {
        DrawCenteredTextNv12(
            outNv12, width, height,
            "RECONNECTING",
            pillY + pillH / 2u,
            badgeScale,
            24, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "DEVICE DISCONNECTED",
            cardY + (cardH * 45u) / 100u,
            titleScale,
            240, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "RECONNECT YOUR ANDROID PHONE TO WINDSPULSE",
            cardY + (cardH * 70u) / 100u,
            subScale,
            195, 140, 118
        );
    } else if (initializing) {
        DrawCenteredTextNv12(
            outNv12, width, height,
            "WINDSPULSE VIRTUAL CAMERA",
            pillY + pillH / 2u,
            badgeScale,
            240, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "STARTING CAMERA...",
            cardY + (cardH * 45u) / 100u,
            titleScale,
            240, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "CONNECTING ANDROID CAMERA PIPELINE",
            cardY + (cardH * 70u) / 100u,
            subScale,
            195, 140, 118
        );
    } else if (paused) {
        DrawCenteredTextNv12(
            outNv12, width, height,
            "WINDSPULSE VIRTUAL CAMERA",
            pillY + pillH / 2u,
            badgeScale,
            240, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "CAMERA PAUSED",
            cardY + (cardH * 45u) / 100u,
            titleScale,
            240, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "CLICK START VIRTUAL WEBCAM IN WINDSPULSE TO RESUME",
            cardY + (cardH * 70u) / 100u,
            subScale,
            195, 140, 118
        );
    } else {
        DrawCenteredTextNv12(
            outNv12, width, height,
            "WINDSPULSE VIRTUAL CAMERA",
            pillY + pillH / 2u,
            badgeScale,
            240, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "NO DEVICE CONNECTED",
            cardY + (cardH * 45u) / 100u,
            titleScale,
            240, 128, 128
        );
        DrawCenteredTextNv12(
            outNv12, width, height,
            "CONNECT PHONE IN WINDSPULSE AND START VIRTUAL WEBCAM",
            cardY + (cardH * 70u) / 100u,
            subScale,
            195, 140, 118
        );
    }

    // Subtle bottom track + smooth animated status bar inside card
    const uint32_t barH = 6u;
    const uint32_t barY = (cardY + cardH - barH - 2u) & ~1u;
    FillSolidRectNv12(outNv12, width, height, cardX + 2u, barY, cardW - 4u, barH, 36, 132, 124);
    const uint32_t segW = ((cardW - 4u) / 5u) & ~1u;
    const uint32_t span = ((cardW - 4u) > segW) ? (cardW - 4u - segW) : 1u;
    const uint32_t segX = (cardX + 2u) + (static_cast<uint32_t>((frameIndex * 6ull) % span) & ~1u);
    FillSolidRectNv12(outNv12, width, height, segX, barY, segW, barH, pillYCol, pillUCol, pillVCol);
}

void SharedFrameSource::ReadOrGenerateNv12To2D(
    uint32_t targetWidth,
    uint32_t targetHeight,
    uint64_t frameIndex,
    uint8_t* dstScan0,
    LONG dstPitch
) {
    if (!dstScan0 || dstPitch < static_cast<LONG>(targetWidth)) {
        return;
    }

    const uint32_t pitch = static_cast<uint32_t>(dstPitch);
    uint32_t state = WP_STREAM_IDLE;
    if (TryCopyLatestSlotTo2D(targetWidth, targetHeight, dstScan0, pitch, state)) {
        return;
    }

    const bool useBars = (state == WP_STREAM_TEST_PATTERN)
        || (m_region == nullptr && GetModuleHandleW(L"windpulse_vcam_test.exe") != nullptr);

    if (pitch == targetWidth) {
        if (useBars) {
            GenerateColorBarsNv12(targetWidth, targetHeight, frameIndex, dstScan0);
        } else {
            GenerateUnavailableSlateNv12(targetWidth, targetHeight, frameIndex, state, dstScan0);
        }
        return;
    }

    const uint32_t packedSize = targetWidth * targetHeight * 3u / 2u;
    if (m_fallbackScratchNv12.size() < packedSize) {
        m_fallbackScratchNv12.resize(packedSize);
    }
    if (useBars) {
        GenerateColorBarsNv12(targetWidth, targetHeight, frameIndex, m_fallbackScratchNv12.data());
    } else {
        GenerateUnavailableSlateNv12(targetWidth, targetHeight, frameIndex, state, m_fallbackScratchNv12.data());
    }
    ScaleCopyNv12To2D(
        m_fallbackScratchNv12.data(),
        targetWidth,
        targetHeight,
        targetWidth,
        dstScan0,
        targetWidth,
        targetHeight,
        pitch
    );
}

void SharedFrameSource::ReadOrGenerateNv12(
    uint32_t targetWidth,
    uint32_t targetHeight,
    uint64_t frameIndex,
    uint8_t* outNv12,
    uint32_t outSizeBytes
) {
    const uint32_t required = targetWidth * targetHeight * 3u / 2u;
    if (!outNv12 || outSizeBytes < required) {
        return;
    }
    ReadOrGenerateNv12To2D(
        targetWidth,
        targetHeight,
        frameIndex,
        outNv12,
        static_cast<LONG>(targetWidth)
    );
}
