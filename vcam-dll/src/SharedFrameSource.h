#pragma once

#include <windows.h>
#include <cstdint>
#include <string>
#include <vector>
#include "shm_layout.h"

class SharedFrameSource {
public:
    SharedFrameSource();
    ~SharedFrameSource();

    SharedFrameSource(const SharedFrameSource&) = delete;
    SharedFrameSource& operator=(const SharedFrameSource&) = delete;

    // Reads the latest NV12 frame into `outNv12` (packed width * height * 3 / 2 bytes).
    // Never blocks waiting for the producer. Always fills `outNv12` with valid NV12 data.
    void ReadOrGenerateNv12(
        uint32_t targetWidth,
        uint32_t targetHeight,
        uint64_t frameIndex,
        uint8_t* outNv12,
        uint32_t outSizeBytes
    );

    // Zero-extra-copy path writing directly into a locked 2D Media Foundation surface.
    void ReadOrGenerateNv12To2D(
        uint32_t targetWidth,
        uint32_t targetHeight,
        uint64_t frameIndex,
        uint8_t* dstScan0,
        LONG dstPitch
    );

    uint64_t PeekWriteCounter();
    bool PeekTargetSize(uint32_t& outWidth, uint32_t& outHeight);

    void NotifyConsumerState(bool active, uint32_t width, uint32_t height, uint32_t fps);
    void Close();

private:
    bool EnsureMapped();
    bool TryQueryPipeForShmPath(std::wstring& outPath);
    std::wstring DefaultShmPath() const;
    bool TryCopyLatestSlotTo2D(
        uint32_t targetWidth,
        uint32_t targetHeight,
        uint8_t* dstScan0,
        uint32_t dstPitch,
        uint32_t& outState
    );
    void GenerateColorBarsNv12(uint32_t width, uint32_t height, uint64_t frameIndex, uint8_t* outNv12);
    void GenerateUnavailableSlateNv12(uint32_t width, uint32_t height, uint64_t frameIndex, uint32_t streamState, uint8_t* outNv12);

    HANDLE m_file = INVALID_HANDLE_VALUE;
    HANDLE m_mapping = nullptr;
    const WPShmRegion* m_region = nullptr;
    ULONGLONG m_lastOpenAttemptMs = 0;
    std::wstring m_shmPath;

    // Scratch buffer used only when generating padded 2D fallback bars/slates.
    std::vector<uint8_t> m_fallbackScratchNv12;
    // Cached static standby slate so unavailable frames only redraw the animated pill track.
    std::vector<uint8_t> m_cachedSlateNv12;
    uint32_t m_cachedSlateW = 0;
    uint32_t m_cachedSlateH = 0;
    uint32_t m_cachedSlateState = 0xFFFFFFFFu;
    uint64_t m_lastWriteCounter = 0;
};
