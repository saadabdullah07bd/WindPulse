#include "MediaStream.h"
#include "MediaSource.h"

#include <ks.h>
#include <ksmedia.h>
#include <mferror.h>

#include <chrono>
#include <cstring>

namespace {

constexpr DWORD kPresetCount = 10;
const struct {
    uint32_t width;
    uint32_t height;
    uint32_t fpsNum;
    uint32_t fpsDen;
} kPresets[kPresetCount] = {
    { 1280, 720, 30, 1 },
    { 1920, 1080, 30, 1 },
    { 720, 1280, 30, 1 },
    { 1080, 1920, 30, 1 },
    { 1280, 720, 60, 1 },
    { 1920, 1080, 60, 1 },
    { 720, 1280, 60, 1 },
    { 1080, 1920, 60, 1 },
    { 3840, 2160, 30, 1 },
    { 2160, 3840, 30, 1 },
};

} // namespace

WindPulseMediaStream::WindPulseMediaStream(WindPulseMediaSource* parent, DWORD streamId)
    : m_parent(parent), m_streamId(streamId) {
}

WindPulseMediaStream::~WindPulseMediaStream() {
    Shutdown();
}

HRESULT WindPulseMediaStream::CreateNv12MediaType(const FormatPreset& fmt, IMFMediaType** ppType) {
    if (!ppType) return E_POINTER;
    *ppType = nullptr;

    Microsoft::WRL::ComPtr<IMFMediaType> type;
    HRESULT hr = MFCreateMediaType(&type);
    if (FAILED(hr)) return hr;

    const uint32_t sampleSize = fmt.width * fmt.height * 3u / 2u;
    const uint64_t avgBitrate = static_cast<uint64_t>(sampleSize) * 8ull * fmt.fpsNum / fmt.fpsDen;

    hr = type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
    if (FAILED(hr)) return hr;
    hr = type->SetGUID(MF_MT_SUBTYPE, MFVideoFormat_NV12);
    if (FAILED(hr)) return hr;
    hr = MFSetAttributeSize(type.Get(), MF_MT_FRAME_SIZE, fmt.width, fmt.height);
    if (FAILED(hr)) return hr;
    hr = MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE, fmt.fpsNum, fmt.fpsDen);
    if (FAILED(hr)) return hr;
    hr = MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE_RANGE_MIN, fmt.fpsNum, fmt.fpsDen);
    if (FAILED(hr)) return hr;
    hr = MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE_RANGE_MAX, fmt.fpsNum, fmt.fpsDen);
    if (FAILED(hr)) return hr;
    hr = MFSetAttributeRatio(type.Get(), MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
    if (FAILED(hr)) return hr;
    hr = type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
    if (FAILED(hr)) return hr;
    hr = type->SetUINT32(MF_MT_DEFAULT_STRIDE, fmt.width);
    if (FAILED(hr)) return hr;
    hr = type->SetUINT32(MF_MT_ALL_SAMPLES_INDEPENDENT, TRUE);
    if (FAILED(hr)) return hr;
    hr = type->SetUINT32(MF_MT_FIXED_SIZE_SAMPLES, TRUE);
    if (FAILED(hr)) return hr;
    hr = type->SetUINT32(MF_MT_SAMPLE_SIZE, sampleSize);
    if (FAILED(hr)) return hr;
    hr = type->SetUINT32(MF_MT_AVG_BITRATE, static_cast<UINT32>((std::min)(avgBitrate, 0xFFFFFFFFull)));
    if (FAILED(hr)) return hr;

    *ppType = type.Detach();
    return S_OK;
}

HRESULT WindPulseMediaStream::Initialize() {
    std::lock_guard<std::mutex> lock(m_mutex);

    HRESULT hr = MFCreateEventQueue(&m_eventQueue);
    if (FAILED(hr)) return hr;

    DWORD defaultIdx = 0;
    uint32_t shmW = 0, shmH = 0;
    if (m_frameSource.PeekTargetSize(shmW, shmH)) {
        for (DWORD i = 0; i < kPresetCount; ++i) {
            if (kPresets[i].width == shmW && kPresets[i].height == shmH) {
                defaultIdx = i;
                break;
            }
        }
        if (defaultIdx == 0 && shmW < shmH) {
            for (DWORD i = 0; i < kPresetCount; ++i) {
                if (kPresets[i].width < kPresets[i].height) {
                    defaultIdx = i;
                    break;
                }
            }
        }
    }

    m_mediaTypes.clear();
    m_mediaTypes.reserve(kPresetCount);
    for (DWORD i = 0; i < kPresetCount; ++i) {
        const DWORD idx = (i == 0) ? defaultIdx : (i == defaultIdx ? 0 : i);
        Microsoft::WRL::ComPtr<IMFMediaType> t;
        hr = CreateNv12MediaType(
            FormatPreset{ kPresets[idx].width, kPresets[idx].height, kPresets[idx].fpsNum, kPresets[idx].fpsDen },
            &t
        );
        if (FAILED(hr)) return hr;
        m_mediaTypes.push_back(t);
    }

    m_currentType = m_mediaTypes[0];
    m_width = kPresets[defaultIdx].width;
    m_height = kPresets[defaultIdx].height;
    m_fpsNum = kPresets[defaultIdx].fpsNum;
    m_fpsDen = kPresets[defaultIdx].fpsDen;

    std::vector<IMFMediaType*> rawTypes;
    rawTypes.reserve(m_mediaTypes.size());
    for (const auto& t : m_mediaTypes) {
        rawTypes.push_back(t.Get());
    }

    hr = MFCreateStreamDescriptor(
        m_streamId,
        static_cast<DWORD>(rawTypes.size()),
        rawTypes.data(),
        &m_streamDesc
    );
    if (FAILED(hr)) return hr;

    Microsoft::WRL::ComPtr<IMFMediaTypeHandler> handler;
    hr = m_streamDesc->GetMediaTypeHandler(&handler);
    if (SUCCEEDED(hr) && handler) {
        handler->SetCurrentMediaType(m_currentType.Get());
    }

    // Stream attributes expected by Windows FrameServer
    m_streamDesc->SetUINT32(MF_DEVICESTREAM_STREAM_ID, m_streamId);
    m_streamDesc->SetGUID(MF_DEVICESTREAM_STREAM_CATEGORY, PINNAME_VIDEO_CAPTURE);
    m_streamDesc->SetUINT32(MF_DEVICESTREAM_FRAMESERVER_SHARED, TRUE);
    m_streamDesc->SetUINT32(MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, MFFrameSourceTypes_Color);
    m_streamDesc->SetUINT32(MF_DEVICESTREAM_MAX_FRAME_BUFFERS, 1);

    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;

    if (riid == IID_IUnknown || riid == IID_IMFMediaEventGenerator || riid == IID_IMFMediaStream || riid == IID_IMFMediaStream2) {
        *ppv = static_cast<IMFMediaStream2*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == IID_IMFMediaTypeHandler) {
        *ppv = static_cast<IMFMediaTypeHandler*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == __uuidof(IKsControl)) {
        *ppv = static_cast<IKsControl*>(this);
        AddRef();
        return S_OK;
    }
    return E_NOINTERFACE;
}

IFACEMETHODIMP_(ULONG) WindPulseMediaStream::AddRef() {
    return m_refCount.fetch_add(1, std::memory_order_relaxed) + 1;
}

IFACEMETHODIMP_(ULONG) WindPulseMediaStream::Release() {
    const ULONG refs = m_refCount.fetch_sub(1, std::memory_order_acq_rel) - 1;
    if (refs == 0) {
        delete this;
    }
    return refs;
}

IFACEMETHODIMP WindPulseMediaStream::GetEvent(DWORD dwFlags, IMFMediaEvent** ppEvent) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->GetEvent(dwFlags, ppEvent);
}

IFACEMETHODIMP WindPulseMediaStream::BeginGetEvent(IMFAsyncCallback* pCallback, IUnknown* punkState) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->BeginGetEvent(pCallback, punkState);
}

IFACEMETHODIMP WindPulseMediaStream::EndGetEvent(IMFAsyncResult* pResult, IMFMediaEvent** ppEvent) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->EndGetEvent(pResult, ppEvent);
}

IFACEMETHODIMP WindPulseMediaStream::QueueEvent(
    MediaEventType met,
    REFGUID guidExtendedType,
    HRESULT hrStatus,
    const PROPVARIANT* pvValue
) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->QueueEventParamVar(met, guidExtendedType, hrStatus, pvValue);
}

IFACEMETHODIMP WindPulseMediaStream::GetMediaSource(IMFMediaSource** ppMediaSource) {
    if (!ppMediaSource) return E_POINTER;
    *ppMediaSource = nullptr;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown || !m_parent) return MF_E_SHUTDOWN;
    return m_parent->QueryInterface(IID_PPV_ARGS(ppMediaSource));
}

IFACEMETHODIMP WindPulseMediaStream::GetStreamDescriptor(IMFStreamDescriptor** ppStreamDescriptor) {
    if (!ppStreamDescriptor) return E_POINTER;
    *ppStreamDescriptor = nullptr;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    *ppStreamDescriptor = m_streamDesc.Get();
    (*ppStreamDescriptor)->AddRef();
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::RequestSample(IUnknown* pToken) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    if (m_streamState != MF_STREAM_STATE_RUNNING) return MF_E_INVALIDREQUEST;

    m_pendingTokens.push(Microsoft::WRL::ComPtr<IUnknown>(pToken));
    m_workerCv.notify_one();
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::SetStreamState(MF_STREAM_STATE value) {
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        if (m_streamState == value) return S_OK;
    }
    if (value == MF_STREAM_STATE_RUNNING) {
        return Start(nullptr, nullptr, false);
    }
    if (value == MF_STREAM_STATE_PAUSED) {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_streamState != MF_STREAM_STATE_RUNNING) {
            return MF_E_INVALID_STATE_TRANSITION;
        }
        m_streamState = MF_STREAM_STATE_PAUSED;
        return S_OK;
    }
    if (value == MF_STREAM_STATE_STOPPED) {
        return Stop(false);
    }
    return MF_E_INVALID_STATE_TRANSITION;
}

IFACEMETHODIMP WindPulseMediaStream::GetStreamState(MF_STREAM_STATE* value) {
    if (!value) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    *value = m_streamState;
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::KsProperty(
    PKSPROPERTY Property,
    ULONG PropertyLength,
    LPVOID /*PropertyData*/,
    ULONG /*DataLength*/,
    ULONG* BytesReturned
) {
    if (BytesReturned) *BytesReturned = 0;
    if (!Property || PropertyLength < sizeof(KSPROPERTY)) return E_INVALIDARG;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}

IFACEMETHODIMP WindPulseMediaStream::KsMethod(
    PKSMETHOD Method,
    ULONG MethodLength,
    LPVOID /*MethodData*/,
    ULONG /*DataLength*/,
    ULONG* BytesReturned
) {
    if (BytesReturned) *BytesReturned = 0;
    if (!Method || MethodLength < sizeof(KSMETHOD)) return E_INVALIDARG;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}

IFACEMETHODIMP WindPulseMediaStream::KsEvent(
    PKSEVENT Event,
    ULONG EventLength,
    LPVOID /*EventData*/,
    ULONG /*DataLength*/,
    ULONG* BytesReturned
) {
    if (BytesReturned) *BytesReturned = 0;
    if (Event && EventLength < sizeof(KSEVENT)) return E_INVALIDARG;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}

IFACEMETHODIMP WindPulseMediaStream::IsMediaTypeSupported(IMFMediaType* pMediaType, IMFMediaType** ppMediaType) {
    if (ppMediaType) *ppMediaType = nullptr;
    if (!pMediaType) return E_POINTER;

    GUID major = GUID_NULL;
    GUID sub = GUID_NULL;
    if (FAILED(pMediaType->GetGUID(MF_MT_MAJOR_TYPE, &major)) || major != MFMediaType_Video) {
        return MF_E_INVALIDMEDIATYPE;
    }
    if (FAILED(pMediaType->GetGUID(MF_MT_SUBTYPE, &sub)) || sub != MFVideoFormat_NV12) {
        return MF_E_INVALIDMEDIATYPE;
    }

    UINT32 w = 0, h = 0;
    if (FAILED(MFGetAttributeSize(pMediaType, MF_MT_FRAME_SIZE, &w, &h))) {
        return MF_E_INVALIDMEDIATYPE;
    }

    UINT32 fpsNum = 30, fpsDen = 1;
    (void)MFGetAttributeRatio(pMediaType, MF_MT_FRAME_RATE, &fpsNum, &fpsDen);

    std::lock_guard<std::mutex> lock(m_mutex);
    for (const auto& t : m_mediaTypes) {
        UINT32 tw = 0, th = 0, tfpsN = 0, tfpsD = 1;
        MFGetAttributeSize(t.Get(), MF_MT_FRAME_SIZE, &tw, &th);
        MFGetAttributeRatio(t.Get(), MF_MT_FRAME_RATE, &tfpsN, &tfpsD);
        if (tw == w && th == h && tfpsN * fpsDen == fpsNum * tfpsD) {
            return S_OK;
        }
    }

    // Also allow matching width/height at default FPS by returning closest preset
    for (const auto& t : m_mediaTypes) {
        UINT32 tw = 0, th = 0;
        MFGetAttributeSize(t.Get(), MF_MT_FRAME_SIZE, &tw, &th);
        if (tw == w && th == h) {
            if (ppMediaType) {
                *ppMediaType = t.Get();
                (*ppMediaType)->AddRef();
            }
            return ppMediaType ? S_FALSE : S_OK;
        }
    }

    return MF_E_INVALIDMEDIATYPE;
}

IFACEMETHODIMP WindPulseMediaStream::GetMediaTypeCount(DWORD* pdwTypeCount) {
    if (!pdwTypeCount) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    *pdwTypeCount = static_cast<DWORD>(m_mediaTypes.size());
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::GetMediaTypeByIndex(DWORD dwIndex, IMFMediaType** ppType) {
    if (!ppType) return E_POINTER;
    *ppType = nullptr;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (dwIndex >= m_mediaTypes.size()) return MF_E_NO_MORE_TYPES;
    *ppType = m_mediaTypes[dwIndex].Get();
    (*ppType)->AddRef();
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::SetCurrentMediaType(IMFMediaType* pMediaType) {
    if (!pMediaType) return E_POINTER;
    HRESULT hr = IsMediaTypeSupported(pMediaType, nullptr);
    if (FAILED(hr)) return hr;

    UINT32 w = 1280, h = 720, fpsN = 30, fpsD = 1;
    MFGetAttributeSize(pMediaType, MF_MT_FRAME_SIZE, &w, &h);
    if (FAILED(MFGetAttributeRatio(pMediaType, MF_MT_FRAME_RATE, &fpsN, &fpsD)) || fpsN == 0 || fpsD == 0) {
        fpsN = 30;
        fpsD = 1;
    }

    std::lock_guard<std::mutex> lock(m_mutex);
    Microsoft::WRL::ComPtr<IMFMediaType> cloned;
    hr = CreateNv12MediaType(FormatPreset{ w, h, fpsN, fpsD }, &cloned);
    if (FAILED(hr)) return hr;

    m_currentType = cloned;
    m_width = w;
    m_height = h;
    m_fpsNum = fpsN;
    m_fpsDen = fpsD;
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::GetCurrentMediaType(IMFMediaType** ppMediaType) {
    if (!ppMediaType) return E_POINTER;
    *ppMediaType = nullptr;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (!m_currentType) return MF_E_NOT_INITIALIZED;
    *ppMediaType = m_currentType.Get();
    (*ppMediaType)->AddRef();
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaStream::GetMajorType(GUID* pguidMajorType) {
    if (!pguidMajorType) return E_POINTER;
    *pguidMajorType = MFMediaType_Video;
    return S_OK;
}

HRESULT WindPulseMediaStream::SetSampleAllocator(IUnknown* pAllocator) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    if (m_streamState == MF_STREAM_STATE_RUNNING) {
        return MF_E_INVALIDREQUEST;
    }
    m_sampleAllocator.Reset();
    if (!pAllocator) return S_OK;
    return pAllocator->QueryInterface(IID_PPV_ARGS(&m_sampleAllocator));
}

HRESULT WindPulseMediaStream::SetD3DManager(IUnknown* pManager) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    if (m_sampleAllocator) {
        return m_sampleAllocator->SetDirectXManager(pManager);
    }
    return S_OK;
}

HRESULT WindPulseMediaStream::Start(IMFMediaType* pMediaType, const PROPVARIANT* pvarStartPosition, bool sendEvent) {
    if (pMediaType) {
        HRESULT mtHr = SetCurrentMediaType(pMediaType);
        if (FAILED(mtHr)) return mtHr;
    }

    std::thread oldThread;
    uint32_t w = 0, h = 0, fps = 30;
    Microsoft::WRL::ComPtr<IMFVideoSampleAllocator> allocator;
    Microsoft::WRL::ComPtr<IMFMediaType> currentType;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    bool notifyStart = false;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;

        const bool wasRunning = (m_streamState == MF_STREAM_STATE_RUNNING);
        m_streamState = MF_STREAM_STATE_RUNNING;
        m_stopWorker = false;
        if (!wasRunning) {
            m_pts100ns = MFGetSystemTime();
            m_frameIndex = 0;
            while (!m_pendingTokens.empty()) m_pendingTokens.pop();
            allocator = m_sampleAllocator;
            currentType = m_currentType;
            notifyStart = true;

            if (m_workerThread.joinable()) {
                oldThread = std::move(m_workerThread);
            }
        }

        w = m_width;
        h = m_height;
        fps = (m_fpsDen > 0) ? (m_fpsNum / m_fpsDen) : 30;
        queue = m_eventQueue;
    }

    if (oldThread.joinable()) {
        oldThread.join();
    }

    if (notifyStart && allocator && currentType) {
        (void)allocator->InitializeSampleAllocator(3, currentType.Get());
    }

    if (notifyStart) {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (!m_isShutdown && m_streamState == MF_STREAM_STATE_RUNNING && !m_workerThread.joinable()) {
            m_workerThread = std::thread(&WindPulseMediaStream::WorkerLoop, this);
        }
    }

    if (notifyStart) {
        m_frameSource.NotifyConsumerState(true, w, h, fps);
    }
    if (sendEvent && queue) {
        return queue->QueueEventParamVar(MEStreamStarted, GUID_NULL, S_OK, pvarStartPosition);
    }
    return S_OK;
}

HRESULT WindPulseMediaStream::Stop(bool sendEvent) {
    std::thread threadToJoin;
    uint32_t w = 0, h = 0, fps = 30;
    Microsoft::WRL::ComPtr<IMFVideoSampleAllocator> allocator;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        m_streamState = MF_STREAM_STATE_STOPPED;
        m_stopWorker = true;
        while (!m_pendingTokens.empty()) m_pendingTokens.pop();
        if (m_workerThread.joinable()) {
            threadToJoin = std::move(m_workerThread);
        }
        w = m_width;
        h = m_height;
        fps = (m_fpsDen > 0) ? (m_fpsNum / m_fpsDen) : 30;
        allocator = m_sampleAllocator;
        queue = m_eventQueue;
    }

    m_workerCv.notify_all();
    if (threadToJoin.joinable()) {
        threadToJoin.join();
    }

    if (allocator) {
        (void)allocator->UninitializeSampleAllocator();
    }
    m_frameSource.NotifyConsumerState(false, w, h, fps);
    if (sendEvent && queue) {
        return queue->QueueEventParamVar(MEStreamStopped, GUID_NULL, S_OK, nullptr);
    }
    return S_OK;
}

HRESULT WindPulseMediaStream::Pause() {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    m_streamState = MF_STREAM_STATE_PAUSED;
    return m_eventQueue->QueueEventParamVar(MEStreamPaused, GUID_NULL, S_OK, nullptr);
}

HRESULT WindPulseMediaStream::Shutdown() {
    std::thread threadToJoin;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    Microsoft::WRL::ComPtr<IMFVideoSampleAllocator> allocator;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return S_OK;
        m_isShutdown = true;
        m_streamState = MF_STREAM_STATE_STOPPED;
        m_stopWorker = true;
        while (!m_pendingTokens.empty()) m_pendingTokens.pop();
        if (m_workerThread.joinable()) {
            threadToJoin = std::move(m_workerThread);
        }
        queue = m_eventQueue;
        allocator = m_sampleAllocator;
        m_sampleAllocator.Reset();
    }

    m_workerCv.notify_all();
    if (threadToJoin.joinable()) {
        threadToJoin.join();
    }

    if (allocator) {
        (void)allocator->UninitializeSampleAllocator();
    }
    m_frameSource.Close();
    if (queue) {
        queue->Shutdown();
    }
    return S_OK;
}

HRESULT WindPulseMediaStream::DeliverSample(IUnknown* pToken) {
    uint32_t w = 0, h = 0, fpsNum = 30, fpsDen = 1;
    LONGLONG pts = 0;
    uint64_t frameIdx = 0;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    Microsoft::WRL::ComPtr<IMFVideoSampleAllocator> allocator;

    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown || m_streamState != MF_STREAM_STATE_RUNNING) return MF_E_SHUTDOWN;
        w = m_width;
        h = m_height;
        fpsNum = m_fpsNum;
        fpsDen = m_fpsDen;
        const LONGLONG sysNow = MFGetSystemTime();
        pts = (sysNow > m_pts100ns) ? sysNow : m_pts100ns;
        frameIdx = m_frameIndex++;
        const LONGLONG duration = (10000000LL * static_cast<LONGLONG>(fpsDen)) / static_cast<LONGLONG>((std::max)(fpsNum, 1u));
        m_pts100ns = pts + 1;
        queue = m_eventQueue;
        allocator = m_sampleAllocator;
    }

    const uint32_t bufSize = w * h * 3u / 2u;
    Microsoft::WRL::ComPtr<IMFSample> sample;
    HRESULT hr = S_OK;

    if (allocator) {
        hr = allocator->AllocateSample(&sample);
        if (FAILED(hr) || !sample) return FAILED(hr) ? hr : E_FAIL;

        Microsoft::WRL::ComPtr<IMFMediaBuffer> buf;
        hr = sample->GetBufferByIndex(0, &buf);
        if (FAILED(hr) || !buf) return FAILED(hr) ? hr : E_FAIL;

        Microsoft::WRL::ComPtr<IMF2DBuffer2> buf2d2;
        Microsoft::WRL::ComPtr<IMF2DBuffer> buf2d;
        if (SUCCEEDED(buf.As(&buf2d2)) && buf2d2) {
            BYTE* scanline0 = nullptr;
            BYTE* bufStart = nullptr;
            LONG pitch = 0;
            DWORD len = 0;
            hr = buf2d2->Lock2DSize(MF2DBuffer_LockFlags_Write, &scanline0, &pitch, &bufStart, &len);
            if (SUCCEEDED(hr) && scanline0) {
                if (pitch >= static_cast<LONG>(w)) {
                    m_frameSource.ReadOrGenerateNv12To2D(w, h, frameIdx, scanline0, pitch);
                } else {
                    if (m_scratchNv12.size() < bufSize) {
                        m_scratchNv12.resize(bufSize);
                    }
                    m_frameSource.ReadOrGenerateNv12(w, h, frameIdx, m_scratchNv12.data(), bufSize);
                    for (uint32_t y = 0; y < h; ++y) {
                        std::memcpy(scanline0 + static_cast<ptrdiff_t>(y) * pitch, m_scratchNv12.data() + static_cast<size_t>(y) * w, w);
                    }
                    BYTE* uvDst = scanline0 + static_cast<ptrdiff_t>(h) * pitch;
                    const uint8_t* uvSrc = m_scratchNv12.data() + static_cast<size_t>(w) * h;
                    for (uint32_t y = 0; y < h / 2u; ++y) {
                        std::memcpy(uvDst + static_cast<ptrdiff_t>(y) * pitch, uvSrc + static_cast<size_t>(y) * w, w);
                    }
                }
                (void)buf2d2->Unlock2D();
            }
        } else if (SUCCEEDED(buf.As(&buf2d)) && buf2d) {
            BYTE* scanline0 = nullptr;
            LONG pitch = 0;
            hr = buf2d->Lock2D(&scanline0, &pitch);
            if (SUCCEEDED(hr) && scanline0) {
                if (pitch >= static_cast<LONG>(w)) {
                    m_frameSource.ReadOrGenerateNv12To2D(w, h, frameIdx, scanline0, pitch);
                } else {
                    if (m_scratchNv12.size() < bufSize) {
                        m_scratchNv12.resize(bufSize);
                    }
                    m_frameSource.ReadOrGenerateNv12(w, h, frameIdx, m_scratchNv12.data(), bufSize);
                    for (uint32_t y = 0; y < h; ++y) {
                        std::memcpy(scanline0 + static_cast<ptrdiff_t>(y) * pitch, m_scratchNv12.data() + static_cast<size_t>(y) * w, w);
                    }
                    BYTE* uvDst = scanline0 + static_cast<ptrdiff_t>(h) * pitch;
                    const uint8_t* uvSrc = m_scratchNv12.data() + static_cast<size_t>(w) * h;
                    for (uint32_t y = 0; y < h / 2u; ++y) {
                        std::memcpy(uvDst + static_cast<ptrdiff_t>(y) * pitch, uvSrc + static_cast<size_t>(y) * w, w);
                    }
                }
                (void)buf2d->Unlock2D();
            }
        } else {
            BYTE* rawPtr = nullptr;
            DWORD maxLen = 0;
            hr = buf->Lock(&rawPtr, &maxLen, nullptr);
            if (SUCCEEDED(hr) && rawPtr && maxLen >= bufSize) {
                m_frameSource.ReadOrGenerateNv12(w, h, frameIdx, rawPtr, bufSize);
                (void)buf->Unlock();
                (void)buf->SetCurrentLength(bufSize);
            } else {
                if (SUCCEEDED(hr)) (void)buf->Unlock();
                return FAILED(hr) ? hr : MF_E_BUFFERTOOSMALL;
            }
        }
    } else {
        Microsoft::WRL::ComPtr<IMFMediaBuffer> buffer;
        hr = MFCreateMemoryBuffer(bufSize, &buffer);
        if (FAILED(hr)) return hr;

        BYTE* rawPtr = nullptr;
        DWORD maxLen = 0;
        hr = buffer->Lock(&rawPtr, &maxLen, nullptr);
        if (FAILED(hr)) return hr;

        if (maxLen >= bufSize) {
            m_frameSource.ReadOrGenerateNv12(w, h, frameIdx, rawPtr, bufSize);
        }
        buffer->Unlock();
        buffer->SetCurrentLength(bufSize);

        hr = MFCreateSample(&sample);
        if (FAILED(hr)) return hr;

        hr = sample->AddBuffer(buffer.Get());
        if (FAILED(hr)) return hr;
    }

    const LONGLONG duration = (10000000LL * static_cast<LONGLONG>(fpsDen)) / static_cast<LONGLONG>((std::max)(fpsNum, 1u));
    sample->SetSampleTime(pts);
    sample->SetSampleDuration(duration);

    if (pToken) {
        sample->SetUnknown(MFSampleExtension_Token, pToken);
    }

    return queue->QueueEventParamUnk(MEMediaSample, GUID_NULL, S_OK, sample.Get());
}

void WindPulseMediaStream::WorkerLoop() {
    auto nextTick = std::chrono::steady_clock::now();
    uint64_t lastWriteCounter = m_frameSource.PeekWriteCounter();

    while (true) {
        Microsoft::WRL::ComPtr<IUnknown> token;
        std::chrono::nanoseconds interval;

        {
            std::unique_lock<std::mutex> lock(m_mutex);
            m_workerCv.wait(lock, [this]() {
                return m_stopWorker || m_isShutdown || !m_pendingTokens.empty();
            });

            if (m_stopWorker || m_isShutdown || m_streamState != MF_STREAM_STATE_RUNNING) {
                break;
            }

            token = std::move(m_pendingTokens.front());
            m_pendingTokens.pop();

            const uint64_t num = (std::max)(m_fpsNum, 1u);
            const uint64_t den = (std::max)(m_fpsDen, 1u);
            interval = std::chrono::nanoseconds((1000000000ull * den) / num);
        }

        bool deliveredEarly = false;
        uint32_t waitPhase = 0;
        while (true) {
            const auto now = std::chrono::steady_clock::now();
            const uint64_t wc = m_frameSource.PeekWriteCounter();
            if (wc != 0 && wc != lastWriteCounter) {
                lastWriteCounter = wc;
                nextTick = now + interval;
                deliveredEarly = true;
                break;
            }
            if (now >= nextTick) {
                break;
            }

            const auto remaining = std::chrono::duration_cast<std::chrono::nanoseconds>(nextTick - now);
            // Adaptive phase-locked wait: sleep most of the frame period first (~5x fewer wakeups
            // than 2ms spin-polling) and tighten to 4ms slices only near expected frame arrival.
            std::chrono::nanoseconds slice;
            if (wc == 0) {
                slice = remaining;
            } else if (waitPhase == 0 && remaining > interval / 2) {
                slice = remaining - (interval / 2);
                waitPhase = 1;
            } else {
                slice = (std::min)(remaining, std::chrono::nanoseconds(4000000));
            }
            std::unique_lock<std::mutex> lock(m_mutex);
            m_workerCv.wait_for(lock, slice, [this]() {
                return m_stopWorker || m_isShutdown || m_streamState != MF_STREAM_STATE_RUNNING;
            });
            if (m_stopWorker || m_isShutdown || m_streamState != MF_STREAM_STATE_RUNNING) {
                return;
            }
        }

        if (!deliveredEarly) {
            nextTick += interval;
            const auto now = std::chrono::steady_clock::now();
            if (nextTick < now) {
                nextTick = now + interval;
            }
            const uint64_t wc = m_frameSource.PeekWriteCounter();
            if (wc != 0) {
                lastWriteCounter = wc;
            }
        }

        {
            std::lock_guard<std::mutex> lock(m_mutex);
            if (m_stopWorker || m_isShutdown || m_streamState != MF_STREAM_STATE_RUNNING) {
                break;
            }
        }

        DeliverSample(token.Get());
    }
}
