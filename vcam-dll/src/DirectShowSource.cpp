#include <windows.h>
#include <dshow.h>
#include <dvdmedia.h>
#include <shlwapi.h>
#include <wrl/client.h>

#include <algorithm>
#include <atomic>
#include <cstdint>
#include <cstring>
#include <mutex>
#include <new>
#include <string>
#include <thread>
#include <vector>

#include "SharedFrameSource.h"
#include "guid.h"

namespace {

constexpr REFERENCE_TIME UNITS_PER_SEC = 10000000LL;
constexpr uint32_t DEFAULT_FPS = 30;

// NV12 subtype GUID {3231564E-0000-0010-8000-00AA00389B71}
const GUID WINDSPULSE_MEDIASUBTYPE_NV12 = {
    0x3231564E, 0x0000, 0x0010, { 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71 }
};

struct FormatEntry {
    GUID subtype;
    uint32_t width;
    uint32_t height;
    uint32_t fps;
    bool topDown = false;
};

HMODULE g_hModule = nullptr;
std::atomic<long> g_serverLocks{ 0 };
std::atomic<long> g_activeObjects{ 0 };

inline uint8_t ClampU8(int v) {
    return static_cast<uint8_t>(v < 0 ? 0 : (v > 255 ? 255 : v));
}

uint32_t CalcImageSizeBytes(const GUID& subtype, uint32_t width, uint32_t height) {
    if (subtype == MEDIASUBTYPE_YUY2) {
        return width * height * 2u;
    }
    if (subtype == MEDIASUBTYPE_RGB24) {
        const uint32_t stride = ((width * 3u + 3u) & ~3u);
        return stride * height;
    }
    // NV12
    return (width * height * 3u) / 2u;
}

void FillMediaType(AM_MEDIA_TYPE* pmt, const FormatEntry& fmt) {
    std::memset(pmt, 0, sizeof(AM_MEDIA_TYPE));
    pmt->majortype = MEDIATYPE_Video;
    pmt->subtype = fmt.subtype;
    pmt->bFixedSizeSamples = TRUE;
    pmt->bTemporalCompression = FALSE;
    pmt->formattype = FORMAT_VideoInfo;
    pmt->cbFormat = sizeof(VIDEOINFOHEADER);

    auto* vih = static_cast<VIDEOINFOHEADER*>(CoTaskMemAlloc(sizeof(VIDEOINFOHEADER)));
    if (vih) {
        std::memset(vih, 0, sizeof(VIDEOINFOHEADER));
        const uint32_t fps = (std::max)(1u, fmt.fps);
        const uint32_t imgSize = CalcImageSizeBytes(fmt.subtype, fmt.width, fmt.height);
        vih->rcSource = { 0, 0, static_cast<LONG>(fmt.width), static_cast<LONG>(fmt.height) };
        vih->rcTarget = vih->rcSource;
        vih->AvgTimePerFrame = UNITS_PER_SEC / fps;
        vih->dwBitRate = imgSize * fps * 8u;
        vih->bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        vih->bmiHeader.biWidth = static_cast<LONG>(fmt.width);
        // Bottom-up DIB for RGB24 unless topDown (-biHeight) was negotiated; top-down for YUV formats.
        vih->bmiHeader.biHeight = (fmt.subtype == MEDIASUBTYPE_RGB24 && fmt.topDown)
            ? -static_cast<LONG>(fmt.height)
            : static_cast<LONG>(fmt.height);
        vih->bmiHeader.biPlanes = 1;
        if (fmt.subtype == MEDIASUBTYPE_YUY2) {
            vih->bmiHeader.biBitCount = 16;
            vih->bmiHeader.biCompression = MAKEFOURCC('Y', 'U', 'Y', '2');
        } else if (fmt.subtype == MEDIASUBTYPE_RGB24) {
            vih->bmiHeader.biBitCount = 24;
            vih->bmiHeader.biCompression = BI_RGB;
        } else {
            vih->bmiHeader.biBitCount = 12;
            vih->bmiHeader.biCompression = MAKEFOURCC('N', 'V', '1', '2');
        }
        vih->bmiHeader.biSizeImage = imgSize;
        pmt->lSampleSize = imgSize;
        pmt->pbFormat = reinterpret_cast<BYTE*>(vih);
    }
}

HRESULT CopyMediaTypeData(AM_MEDIA_TYPE* dst, const AM_MEDIA_TYPE* src) {
    if (!dst || !src) return E_POINTER;
    *dst = *src;
    dst->pbFormat = nullptr;
    dst->pUnk = nullptr;
    if (src->cbFormat > 0 && src->pbFormat) {
        dst->pbFormat = static_cast<BYTE*>(CoTaskMemAlloc(src->cbFormat));
        if (!dst->pbFormat) return E_OUTOFMEMORY;
        std::memcpy(dst->pbFormat, src->pbFormat, src->cbFormat);
    }
    if (src->pUnk) {
        src->pUnk->AddRef();
        dst->pUnk = src->pUnk;
    }
    return S_OK;
}

void FreeMediaTypeData(AM_MEDIA_TYPE* mt) {
    if (!mt) return;
    if (mt->cbFormat > 0 && mt->pbFormat) {
        CoTaskMemFree(mt->pbFormat);
        mt->pbFormat = nullptr;
        mt->cbFormat = 0;
    }
    if (mt->pUnk) {
        mt->pUnk->Release();
        mt->pUnk = nullptr;
    }
}

AM_MEDIA_TYPE* AllocCopyMediaType(const AM_MEDIA_TYPE* src) {
    auto* pmt = static_cast<AM_MEDIA_TYPE*>(CoTaskMemAlloc(sizeof(AM_MEDIA_TYPE)));
    if (!pmt) return nullptr;
    if (FAILED(CopyMediaTypeData(pmt, src))) {
        CoTaskMemFree(pmt);
        return nullptr;
    }
    return pmt;
}

void ConvertNv12ToYuy2(const uint8_t* nv12, uint32_t w, uint32_t h, uint8_t* yuy2) {
    const uint8_t* yPlane = nv12;
    const uint8_t* uvPlane = nv12 + static_cast<size_t>(w) * h;
    for (uint32_t y = 0; y < h; ++y) {
        const uint8_t* yRow = yPlane + static_cast<size_t>(y) * w;
        const uint8_t* uvRow = uvPlane + static_cast<size_t>(y / 2u) * w;
        uint8_t* dst = yuy2 + static_cast<size_t>(y) * w * 2u;
        for (uint32_t x = 0; x + 1 < w; x += 2) {
            dst[x * 2u + 0] = yRow[x];
            dst[x * 2u + 1] = uvRow[x];
            dst[x * 2u + 2] = yRow[x + 1];
            dst[x * 2u + 3] = uvRow[x + 1];
        }
    }
}

void ConvertNv12ToRgb24(const uint8_t* nv12, uint32_t w, uint32_t h, uint8_t* rgb, uint32_t dstStride, bool topDown) {
    const uint8_t* yPlane = nv12;
    const uint8_t* uvPlane = nv12 + static_cast<size_t>(w) * h;
    for (uint32_t y = 0; y < h; ++y) {
        const uint8_t* yRow = yPlane + static_cast<size_t>(y) * w;
        const uint8_t* uvRow = uvPlane + static_cast<size_t>(y / 2u) * w;
        const uint32_t dstRow = topDown ? y : (h - 1u - y);
        uint8_t* dst = rgb + static_cast<size_t>(dstRow) * dstStride;
        for (uint32_t x = 0; x < w; ++x) {
            const uint32_t uvIdx = (x & ~1u);
            const int c = static_cast<int>(yRow[x]) - 16;
            const int d = static_cast<int>(uvRow[uvIdx]) - 128;
            const int e = static_cast<int>(uvRow[uvIdx + 1u]) - 128;
            const int c298 = 298 * (c < 0 ? 0 : c);
            const int r = (c298 + 409 * e + 128) >> 8;
            const int g = (c298 - 100 * d - 208 * e + 128) >> 8;
            const int b = (c298 + 516 * d + 128) >> 8;
            dst[x * 3u + 0] = ClampU8(b);
            dst[x * 3u + 1] = ClampU8(g);
            dst[x * 3u + 2] = ClampU8(r);
        }
    }
}

bool ExtractVideoInfo(const AM_MEDIA_TYPE* pmt, FormatEntry& outFmt) {
    if (!pmt || pmt->majortype != MEDIATYPE_Video) return false;
    if (pmt->subtype != MEDIASUBTYPE_YUY2 &&
        pmt->subtype != MEDIASUBTYPE_RGB24 &&
        pmt->subtype != WINDSPULSE_MEDIASUBTYPE_NV12) {
        return false;
    }

    BITMAPINFOHEADER* bmi = nullptr;
    REFERENCE_TIME avgTime = UNITS_PER_SEC / DEFAULT_FPS;
    if (pmt->formattype == FORMAT_VideoInfo && pmt->cbFormat >= sizeof(VIDEOINFOHEADER) && pmt->pbFormat) {
        auto* vih = reinterpret_cast<VIDEOINFOHEADER*>(pmt->pbFormat);
        bmi = &vih->bmiHeader;
        if (vih->AvgTimePerFrame > 0) avgTime = vih->AvgTimePerFrame;
    } else if (pmt->formattype == FORMAT_VideoInfo2 && pmt->cbFormat >= sizeof(VIDEOINFOHEADER2) && pmt->pbFormat) {
        auto* vih2 = reinterpret_cast<VIDEOINFOHEADER2*>(pmt->pbFormat);
        bmi = &vih2->bmiHeader;
        if (vih2->AvgTimePerFrame > 0) avgTime = vih2->AvgTimePerFrame;
    } else {
        return false;
    }

    const int32_t w = bmi->biWidth;
    const int32_t h = bmi->biHeight < 0 ? -bmi->biHeight : bmi->biHeight;
    if (w < 16 || h < 16 || w > 4096 || h > 4096 || (w & 1) || (h & 1)) {
        return false;
    }

    outFmt.subtype = pmt->subtype;
    outFmt.width = static_cast<uint32_t>(w);
    outFmt.height = static_cast<uint32_t>(h);
    outFmt.fps = static_cast<uint32_t>((std::max)(1LL, (std::min)(120LL, UNITS_PER_SEC / avgTime)));
    outFmt.topDown = (bmi->biHeight < 0);
    return true;
}

class WindPulseDsFilter;
class WindPulseDsPin;

class WindPulseEnumMediaTypes final : public IEnumMediaTypes {
public:
    WindPulseEnumMediaTypes(std::vector<FormatEntry> formats, size_t index)
        : m_formats(std::move(formats)), m_index(index) {
        g_activeObjects.fetch_add(1, std::memory_order_relaxed);
    }

    ~WindPulseEnumMediaTypes() {
        g_activeObjects.fetch_sub(1, std::memory_order_relaxed);
    }

    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (riid == IID_IUnknown || riid == IID_IEnumMediaTypes) {
            *ppv = static_cast<IEnumMediaTypes*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }

    IFACEMETHODIMP_(ULONG) AddRef() override {
        return m_refCount.fetch_add(1, std::memory_order_relaxed) + 1;
    }

    IFACEMETHODIMP_(ULONG) Release() override {
        const ULONG refs = m_refCount.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (refs == 0) delete this;
        return refs;
    }

    IFACEMETHODIMP Next(ULONG cMediaTypes, AM_MEDIA_TYPE** ppMediaTypes, ULONG* pcFetched) override {
        if (!ppMediaTypes) return E_POINTER;
        if (cMediaTypes > 1 && !pcFetched) return E_INVALIDARG;

        ULONG fetched = 0;
        while (fetched < cMediaTypes && m_index < m_formats.size()) {
            AM_MEDIA_TYPE mt{};
            FillMediaType(&mt, m_formats[m_index]);
            AM_MEDIA_TYPE* copy = AllocCopyMediaType(&mt);
            FreeMediaTypeData(&mt);
            if (!copy) {
                for (ULONG i = 0; i < fetched; ++i) {
                    FreeMediaTypeData(ppMediaTypes[i]);
                    CoTaskMemFree(ppMediaTypes[i]);
                    ppMediaTypes[i] = nullptr;
                }
                if (pcFetched) *pcFetched = 0;
                return E_OUTOFMEMORY;
            }
            ppMediaTypes[fetched++] = copy;
            ++m_index;
        }

        if (pcFetched) *pcFetched = fetched;
        return (fetched == cMediaTypes) ? S_OK : S_FALSE;
    }

    IFACEMETHODIMP Skip(ULONG cMediaTypes) override {
        const size_t remaining = m_formats.size() - m_index;
        if (cMediaTypes > remaining) {
            m_index = m_formats.size();
            return S_FALSE;
        }
        m_index += cMediaTypes;
        return S_OK;
    }

    IFACEMETHODIMP Reset() override {
        m_index = 0;
        return S_OK;
    }

    IFACEMETHODIMP Clone(IEnumMediaTypes** ppEnum) override {
        if (!ppEnum) return E_POINTER;
        auto* clone = new (std::nothrow) WindPulseEnumMediaTypes(m_formats, m_index);
        if (!clone) return E_OUTOFMEMORY;
        *ppEnum = clone;
        return S_OK;
    }

private:
    std::atomic<ULONG> m_refCount{ 1 };
    std::vector<FormatEntry> m_formats;
    size_t m_index{ 0 };
};

class WindPulseEnumPins final : public IEnumPins {
public:
    WindPulseEnumPins(IPin* pin, size_t index)
        : m_pin(pin), m_index(index) {
        if (m_pin) m_pin->AddRef();
        g_activeObjects.fetch_add(1, std::memory_order_relaxed);
    }

    ~WindPulseEnumPins() {
        if (m_pin) m_pin->Release();
        g_activeObjects.fetch_sub(1, std::memory_order_relaxed);
    }

    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (riid == IID_IUnknown || riid == IID_IEnumPins) {
            *ppv = static_cast<IEnumPins*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }

    IFACEMETHODIMP_(ULONG) AddRef() override {
        return m_refCount.fetch_add(1, std::memory_order_relaxed) + 1;
    }

    IFACEMETHODIMP_(ULONG) Release() override {
        const ULONG refs = m_refCount.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (refs == 0) delete this;
        return refs;
    }

    IFACEMETHODIMP Next(ULONG cPins, IPin** ppPins, ULONG* pcFetched) override {
        if (!ppPins) return E_POINTER;
        if (cPins > 1 && !pcFetched) return E_INVALIDARG;
        ULONG fetched = 0;
        if (cPins >= 1 && m_index == 0 && m_pin) {
            m_pin->AddRef();
            ppPins[0] = m_pin;
            fetched = 1;
            m_index = 1;
        }
        if (pcFetched) *pcFetched = fetched;
        return (fetched == cPins) ? S_OK : S_FALSE;
    }

    IFACEMETHODIMP Skip(ULONG cPins) override {
        if (m_index == 0 && cPins >= 1) {
            m_index = 1;
            return (cPins == 1) ? S_OK : S_FALSE;
        }
        return (cPins == 0) ? S_OK : S_FALSE;
    }

    IFACEMETHODIMP Reset() override {
        m_index = 0;
        return S_OK;
    }

    IFACEMETHODIMP Clone(IEnumPins** ppEnum) override {
        if (!ppEnum) return E_POINTER;
        auto* clone = new (std::nothrow) WindPulseEnumPins(m_pin, m_index);
        if (!clone) return E_OUTOFMEMORY;
        *ppEnum = clone;
        return S_OK;
    }

private:
    std::atomic<ULONG> m_refCount{ 1 };
    IPin* m_pin{ nullptr };
    size_t m_index{ 0 };
};

class WindPulseDsPin final
    : public IPin
    , public IAMStreamConfig
    , public IKsPropertySet
    , public IAMLatency {
public:
    explicit WindPulseDsPin(WindPulseDsFilter* filter);
    ~WindPulseDsPin();

    // IUnknown
    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override;
    IFACEMETHODIMP_(ULONG) AddRef() override;
    IFACEMETHODIMP_(ULONG) Release() override;

    // IPin
    IFACEMETHODIMP Connect(IPin* pReceivePin, const AM_MEDIA_TYPE* pmt) override;
    IFACEMETHODIMP ReceiveConnection(IPin* pConnector, const AM_MEDIA_TYPE* pmt) override;
    IFACEMETHODIMP Disconnect() override;
    IFACEMETHODIMP ConnectedTo(IPin** pPin) override;
    IFACEMETHODIMP ConnectionMediaType(AM_MEDIA_TYPE* pmt) override;
    IFACEMETHODIMP QueryPinInfo(PIN_INFO* pInfo) override;
    IFACEMETHODIMP QueryDirection(PIN_DIRECTION* pPinDir) override;
    IFACEMETHODIMP QueryId(LPWSTR* Id) override;
    IFACEMETHODIMP QueryAccept(const AM_MEDIA_TYPE* pmt) override;
    IFACEMETHODIMP EnumMediaTypes(IEnumMediaTypes** ppEnum) override;
    IFACEMETHODIMP QueryInternalConnections(IPin** apPin, ULONG* nPin) override;
    IFACEMETHODIMP EndOfStream() override;
    IFACEMETHODIMP BeginFlush() override;
    IFACEMETHODIMP EndFlush() override;
    IFACEMETHODIMP NewSegment(REFERENCE_TIME tStart, REFERENCE_TIME tStop, double dRate) override;

    // IAMStreamConfig
    IFACEMETHODIMP SetFormat(AM_MEDIA_TYPE* pmt) override;
    IFACEMETHODIMP GetFormat(AM_MEDIA_TYPE** ppmt) override;
    IFACEMETHODIMP GetNumberOfCapabilities(int* piCount, int* piSize) override;
    IFACEMETHODIMP GetStreamCaps(int iIndex, AM_MEDIA_TYPE** ppmt, BYTE* pSCC) override;

    // IKsPropertySet
    IFACEMETHODIMP Set(REFGUID guidPropSet, DWORD dwPropID, LPVOID pInstanceData, DWORD cbInstanceData, LPVOID pPropData, DWORD cbPropData) override;
    IFACEMETHODIMP Get(REFGUID guidPropSet, DWORD dwPropID, LPVOID pInstanceData, DWORD cbInstanceData, LPVOID pPropData, DWORD cbPropData, DWORD* pcbReturned) override;
    IFACEMETHODIMP QuerySupported(REFGUID guidPropSet, DWORD dwPropID, DWORD* pTypeSupport) override;

    // IAMLatency
    IFACEMETHODIMP GetLatency(REFERENCE_TIME* prtLatency) override;

    // Filter state control hooks
    HRESULT OnPause();
    HRESULT OnRun(REFERENCE_TIME tStart);
    HRESULT OnStop();

private:
    std::vector<FormatEntry> BuildCapabilities() const;
    HRESULT DecideBufferSize(IMemAllocator* pAlloc, const FormatEntry& fmt);
    void WorkerLoop();

    WindPulseDsFilter* m_filter{ nullptr }; // Non-owning back-pointer; filter owns lifetime
    std::atomic<ULONG> m_refCount{ 0 };
    mutable std::mutex m_mutex;

    Microsoft::WRL::ComPtr<IPin> m_connectedPin;
    Microsoft::WRL::ComPtr<IMemInputPin> m_inputPin;
    Microsoft::WRL::ComPtr<IMemAllocator> m_allocator;

    FormatEntry m_activeFmt{ MEDIASUBTYPE_YUY2, 1280, 720, 30 };
    bool m_hasExplicitFormat{ false };
    AM_MEDIA_TYPE m_connectedMt{};
    bool m_hasConnectedMt{ false };

    mutable SharedFrameSource m_frameSource;
    std::atomic<bool> m_running{ false };
    std::atomic<bool> m_stopWorker{ false };
    std::thread m_workerThread;
    REFERENCE_TIME m_streamStart{ 0 };
};

class WindPulseDsFilter final
    : public IBaseFilter
    , public IAMFilterMiscFlags {
public:
    WindPulseDsFilter() {
        g_activeObjects.fetch_add(1, std::memory_order_relaxed);
        m_pin = new (std::nothrow) WindPulseDsPin(this);
    }

    ~WindPulseDsFilter() {
        if (m_pin) {
            m_pin->OnStop();
            m_pin->Disconnect();
            delete m_pin;
            m_pin = nullptr;
        }
        g_activeObjects.fetch_sub(1, std::memory_order_relaxed);
    }

    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (riid == IID_IUnknown || riid == IID_IPersist || riid == IID_IMediaFilter || riid == IID_IBaseFilter) {
            *ppv = static_cast<IBaseFilter*>(this);
            AddRef();
            return S_OK;
        }
        if (riid == IID_IAMFilterMiscFlags) {
            *ppv = static_cast<IAMFilterMiscFlags*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }

    IFACEMETHODIMP_(ULONG) AddRef() override {
        return m_refCount.fetch_add(1, std::memory_order_relaxed) + 1;
    }

    IFACEMETHODIMP_(ULONG) Release() override {
        const ULONG refs = m_refCount.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (refs == 0) delete this;
        return refs;
    }

    // IPersist
    IFACEMETHODIMP GetClassID(CLSID* pClassID) override {
        if (!pClassID) return E_POINTER;
        *pClassID = CLSID_WindPulseDirectShowCam;
        return S_OK;
    }

    // IMediaFilter
    IFACEMETHODIMP Stop() override {
        std::lock_guard<std::mutex> lock(m_mutex);
        m_state = State_Stopped;
        if (m_pin) m_pin->OnStop();
        return S_OK;
    }

    IFACEMETHODIMP Pause() override {
        std::lock_guard<std::mutex> lock(m_mutex);
        m_state = State_Paused;
        return m_pin ? m_pin->OnPause() : S_OK;
    }

    IFACEMETHODIMP Run(REFERENCE_TIME tStart) override {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_state == State_Stopped && m_pin) {
            const HRESULT pauseHr = m_pin->OnPause();
            if (FAILED(pauseHr)) return pauseHr;
        }
        m_state = State_Running;
        return m_pin ? m_pin->OnRun(tStart) : S_OK;
    }

    IFACEMETHODIMP GetState(DWORD /*dwMilliSecsTimeout*/, FILTER_STATE* State) override {
        if (!State) return E_POINTER;
        std::lock_guard<std::mutex> lock(m_mutex);
        *State = m_state;
        return S_OK;
    }

    IFACEMETHODIMP SetSyncSource(IReferenceClock* pClock) override {
        std::lock_guard<std::mutex> lock(m_mutex);
        m_clock = pClock;
        return S_OK;
    }

    IFACEMETHODIMP GetSyncSource(IReferenceClock** pClock) override {
        if (!pClock) return E_POINTER;
        std::lock_guard<std::mutex> lock(m_mutex);
        *pClock = m_clock.Get();
        if (*pClock) (*pClock)->AddRef();
        return S_OK;
    }

    // IBaseFilter
    IFACEMETHODIMP EnumPins(IEnumPins** ppEnum) override {
        if (!ppEnum) return E_POINTER;
        auto* enumPins = new (std::nothrow) WindPulseEnumPins(m_pin, 0);
        if (!enumPins) return E_OUTOFMEMORY;
        *ppEnum = enumPins;
        return S_OK;
    }

    IFACEMETHODIMP FindPin(LPCWSTR Id, IPin** ppPin) override {
        if (!ppPin) return E_POINTER;
        *ppPin = nullptr;
        if (!Id || !m_pin) return VFW_E_NOT_FOUND;
        if (wcscmp(Id, L"Capture") == 0) {
            m_pin->AddRef();
            *ppPin = m_pin;
            return S_OK;
        }
        return VFW_E_NOT_FOUND;
    }

    IFACEMETHODIMP QueryFilterInfo(FILTER_INFO* pInfo) override {
        if (!pInfo) return E_POINTER;
        std::lock_guard<std::mutex> lock(m_mutex);
        wcsncpy_s(pInfo->achName, m_name.c_str(), _TRUNCATE);
        pInfo->pGraph = m_graph.Get();
        if (pInfo->pGraph) pInfo->pGraph->AddRef();
        return S_OK;
    }

    IFACEMETHODIMP JoinFilterGraph(IFilterGraph* pGraph, LPCWSTR pName) override {
        std::lock_guard<std::mutex> lock(m_mutex);
        m_graph = pGraph;
        m_name = pName ? pName : WINDSPULSE_FRIENDLY_NAME;
        return S_OK;
    }

    IFACEMETHODIMP QueryVendorInfo(LPWSTR* pVendorInfo) override {
        if (!pVendorInfo) return E_POINTER;
        constexpr wchar_t kVendor[] = L"WindPulse Virtual Camera (DirectShow)";
        const size_t bytes = sizeof(kVendor);
        *pVendorInfo = static_cast<LPWSTR>(CoTaskMemAlloc(bytes));
        if (!*pVendorInfo) return E_OUTOFMEMORY;
        std::memcpy(*pVendorInfo, kVendor, bytes);
        return S_OK;
    }

    // IAMFilterMiscFlags
    IFACEMETHODIMP_(ULONG) GetMiscFlags() override {
        return AM_FILTER_MISC_FLAGS_IS_SOURCE;
    }

    FILTER_STATE CurrentState() const {
        std::lock_guard<std::mutex> lock(m_mutex);
        return m_state;
    }

private:
    std::atomic<ULONG> m_refCount{ 1 };
    mutable std::mutex m_mutex;
    FILTER_STATE m_state{ State_Stopped };
    Microsoft::WRL::ComPtr<IReferenceClock> m_clock;
    Microsoft::WRL::ComPtr<IFilterGraph> m_graph;
    std::wstring m_name{ WINDSPULSE_FRIENDLY_NAME };
    WindPulseDsPin* m_pin{ nullptr };
};

// WindPulseDsPin implementation

WindPulseDsPin::WindPulseDsPin(WindPulseDsFilter* filter)
    : m_filter(filter) {
    FillMediaType(&m_connectedMt, m_activeFmt);
}

WindPulseDsPin::~WindPulseDsPin() {
    OnStop();
    FreeMediaTypeData(&m_connectedMt);
}

IFACEMETHODIMP WindPulseDsPin::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;
    if (riid == IID_IUnknown || riid == IID_IPin) {
        *ppv = static_cast<IPin*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == IID_IAMStreamConfig) {
        *ppv = static_cast<IAMStreamConfig*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == IID_IKsPropertySet) {
        *ppv = static_cast<IKsPropertySet*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == IID_IAMLatency) {
        *ppv = static_cast<IAMLatency*>(this);
        AddRef();
        return S_OK;
    }
    return E_NOINTERFACE;
}

IFACEMETHODIMP_(ULONG) WindPulseDsPin::AddRef() {
    m_refCount.fetch_add(1, std::memory_order_relaxed);
    return m_filter ? m_filter->AddRef() : 1;
}

IFACEMETHODIMP_(ULONG) WindPulseDsPin::Release() {
    m_refCount.fetch_sub(1, std::memory_order_acq_rel);
    return m_filter ? m_filter->Release() : 0;
}

std::vector<FormatEntry> WindPulseDsPin::BuildCapabilities() const {
    std::vector<FormatEntry> list;
    uint32_t liveW = 1280, liveH = 720;
    m_frameSource.PeekTargetSize(liveW, liveH);

    auto appendGeom = [&](uint32_t w, uint32_t h) {
        for (const auto& entry : list) {
            if (entry.width == w && entry.height == h) return;
        }
        list.push_back({ MEDIASUBTYPE_YUY2, w, h, 30 });
        list.push_back({ MEDIASUBTYPE_RGB24, w, h, 30 });
        list.push_back({ WINDSPULSE_MEDIASUBTYPE_NV12, w, h, 30 });
    };

    if (m_hasExplicitFormat) {
        appendGeom(m_activeFmt.width, m_activeFmt.height);
    }
    if (liveW >= 320 && liveH >= 240) {
        appendGeom(liveW, liveH);
    }
    appendGeom(1280, 720);
    appendGeom(1920, 1080);
    appendGeom(640, 480);
    return list;
}

HRESULT WindPulseDsPin::DecideBufferSize(IMemAllocator* pAlloc, const FormatEntry& fmt) {
    if (!pAlloc) return E_POINTER;
    ALLOCATOR_PROPERTIES req{};
    req.cBuffers = 2;
    req.cbBuffer = static_cast<long>(CalcImageSizeBytes(fmt.subtype, fmt.width, fmt.height));
    req.cbAlign = 1;
    req.cbPrefix = 0;

    ALLOCATOR_PROPERTIES actual{};
    HRESULT hr = pAlloc->SetProperties(&req, &actual);
    if (FAILED(hr)) return hr;
    if (actual.cbBuffer < req.cbBuffer) {
        return E_FAIL;
    }
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::Connect(IPin* pReceivePin, const AM_MEDIA_TYPE* pmt) {
    if (!pReceivePin) return E_POINTER;

    std::unique_lock<std::mutex> lock(m_mutex);
    if (m_connectedPin) return VFW_E_ALREADY_CONNECTED;
    if (m_filter && m_filter->CurrentState() != State_Stopped) {
        return VFW_E_NOT_STOPPED;
    }

    FormatEntry candidateFmt = m_activeFmt;
    if (pmt) {
        if (!ExtractVideoInfo(pmt, candidateFmt)) {
            return VFW_E_TYPE_NOT_ACCEPTED;
        }
    } else if (!m_hasExplicitFormat) {
        uint32_t liveW = 1280, liveH = 720;
        if (m_frameSource.PeekTargetSize(liveW, liveH) && liveW >= 320 && liveH >= 240) {
            candidateFmt.width = liveW;
            candidateFmt.height = liveH;
        }
    }

    std::vector<FormatEntry> tryList;
    if (pmt) {
        tryList.push_back(candidateFmt);
    } else {
        tryList.push_back(candidateFmt);
        for (const auto& f : BuildCapabilities()) {
            tryList.push_back(f);
        }
    }

    Microsoft::WRL::ComPtr<IMemInputPin> memInputPin;
    HRESULT hr = pReceivePin->QueryInterface(IID_IMemInputPin, reinterpret_cast<void**>(memInputPin.GetAddressOf()));
    if (FAILED(hr) || !memInputPin) {
        return VFW_E_NO_TRANSPORT;
    }

    bool connected = false;
    AM_MEDIA_TYPE acceptedMt{};
    FormatEntry acceptedFmt = candidateFmt;

    for (const auto& fmt : tryList) {
        AM_MEDIA_TYPE testMt{};
        FillMediaType(&testMt, fmt);
        if (pmt && pmt->cbFormat >= sizeof(VIDEOINFOHEADER)) {
            // Preserve explicit caller media type if compatible
            AM_MEDIA_TYPE callerCopy{};
            if (SUCCEEDED(CopyMediaTypeData(&callerCopy, pmt))) {
                FreeMediaTypeData(&testMt);
                testMt = callerCopy;
            }
        }
        lock.unlock();
        hr = pReceivePin->ReceiveConnection(this, &testMt);
        lock.lock();
        if (SUCCEEDED(hr)) {
            acceptedMt = testMt;
            acceptedFmt = fmt;
            connected = true;
            break;
        }
        FreeMediaTypeData(&testMt);
        if (pmt) break;
    }

    if (!connected) {
        return VFW_E_NO_ACCEPTABLE_TYPES;
    }

    Microsoft::WRL::ComPtr<IMemAllocator> allocator;
    hr = memInputPin->GetAllocator(allocator.GetAddressOf());
    if (FAILED(hr) || !allocator) {
        hr = CoCreateInstance(
            CLSID_MemoryAllocator,
            nullptr,
            CLSCTX_INPROC_SERVER,
            IID_IMemAllocator,
            reinterpret_cast<void**>(allocator.GetAddressOf())
        );
        if (FAILED(hr) || !allocator) {
            FreeMediaTypeData(&acceptedMt);
            pReceivePin->Disconnect();
            return hr;
        }
    }

    hr = DecideBufferSize(allocator.Get(), acceptedFmt);
    if (FAILED(hr)) {
        FreeMediaTypeData(&acceptedMt);
        pReceivePin->Disconnect();
        return hr;
    }

    hr = memInputPin->NotifyAllocator(allocator.Get(), FALSE);
    if (FAILED(hr) && hr != E_NOTIMPL) {
        FreeMediaTypeData(&acceptedMt);
        pReceivePin->Disconnect();
        return hr;
    }

    FreeMediaTypeData(&m_connectedMt);
    m_connectedMt = acceptedMt;
    m_hasConnectedMt = true;
    m_activeFmt = acceptedFmt;
    m_connectedPin = pReceivePin;
    m_inputPin = memInputPin;
    m_allocator = allocator;
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::ReceiveConnection(IPin* /*pConnector*/, const AM_MEDIA_TYPE* /*pmt*/) {
    return VFW_E_INVALID_DIRECTION;
}

IFACEMETHODIMP WindPulseDsPin::Disconnect() {
    OnStop();
    std::lock_guard<std::mutex> lock(m_mutex);
    if (!m_connectedPin) return S_FALSE;
    m_allocator.Reset();
    m_inputPin.Reset();
    m_connectedPin.Reset();
    m_hasConnectedMt = false;
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::ConnectedTo(IPin** pPin) {
    if (!pPin) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (!m_connectedPin) {
        *pPin = nullptr;
        return VFW_E_NOT_CONNECTED;
    }
    *pPin = m_connectedPin.Get();
    (*pPin)->AddRef();
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::ConnectionMediaType(AM_MEDIA_TYPE* pmt) {
    if (!pmt) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (!m_connectedPin || !m_hasConnectedMt) {
        std::memset(pmt, 0, sizeof(AM_MEDIA_TYPE));
        return VFW_E_NOT_CONNECTED;
    }
    return CopyMediaTypeData(pmt, &m_connectedMt);
}

IFACEMETHODIMP WindPulseDsPin::QueryPinInfo(PIN_INFO* pInfo) {
    if (!pInfo) return E_POINTER;
    pInfo->pFilter = m_filter;
    if (pInfo->pFilter) pInfo->pFilter->AddRef();
    pInfo->dir = PINDIR_OUTPUT;
    wcscpy_s(pInfo->achName, L"Capture");
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::QueryDirection(PIN_DIRECTION* pPinDir) {
    if (!pPinDir) return E_POINTER;
    *pPinDir = PINDIR_OUTPUT;
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::QueryId(LPWSTR* Id) {
    if (!Id) return E_POINTER;
    constexpr wchar_t kPinId[] = L"Capture";
    *Id = static_cast<LPWSTR>(CoTaskMemAlloc(sizeof(kPinId)));
    if (!*Id) return E_OUTOFMEMORY;
    std::memcpy(*Id, kPinId, sizeof(kPinId));
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::QueryAccept(const AM_MEDIA_TYPE* pmt) {
    FormatEntry fmt{};
    return ExtractVideoInfo(pmt, fmt) ? S_OK : S_FALSE;
}

IFACEMETHODIMP WindPulseDsPin::EnumMediaTypes(IEnumMediaTypes** ppEnum) {
    if (!ppEnum) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    auto* enumMt = new (std::nothrow) WindPulseEnumMediaTypes(BuildCapabilities(), 0);
    if (!enumMt) return E_OUTOFMEMORY;
    *ppEnum = enumMt;
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::QueryInternalConnections(IPin** /*apPin*/, ULONG* /*nPin*/) {
    return E_NOTIMPL;
}

IFACEMETHODIMP WindPulseDsPin::EndOfStream() { return S_OK; }
IFACEMETHODIMP WindPulseDsPin::BeginFlush() { return S_OK; }
IFACEMETHODIMP WindPulseDsPin::EndFlush() { return S_OK; }
IFACEMETHODIMP WindPulseDsPin::NewSegment(REFERENCE_TIME, REFERENCE_TIME, double) { return S_OK; }

IFACEMETHODIMP WindPulseDsPin::SetFormat(AM_MEDIA_TYPE* pmt) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (!pmt) {
        m_hasExplicitFormat = false;
        return S_OK;
    }
    FormatEntry fmt{};
    if (!ExtractVideoInfo(pmt, fmt)) {
        return VFW_E_INVALIDMEDIATYPE;
    }
    m_activeFmt = fmt;
    m_hasExplicitFormat = true;
    FreeMediaTypeData(&m_connectedMt);
    FillMediaType(&m_connectedMt, fmt);
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::GetFormat(AM_MEDIA_TYPE** ppmt) {
    if (!ppmt) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    AM_MEDIA_TYPE mt{};
    FormatEntry fmt = m_activeFmt;
    if (!m_hasExplicitFormat && !m_connectedPin) {
        uint32_t liveW = 1280, liveH = 720;
        if (m_frameSource.PeekTargetSize(liveW, liveH) && liveW >= 320 && liveH >= 240) {
            fmt.width = liveW;
            fmt.height = liveH;
        }
    }
    FillMediaType(&mt, fmt);
    *ppmt = AllocCopyMediaType(&mt);
    FreeMediaTypeData(&mt);
    return *ppmt ? S_OK : E_OUTOFMEMORY;
}

IFACEMETHODIMP WindPulseDsPin::GetNumberOfCapabilities(int* piCount, int* piSize) {
    if (!piCount || !piSize) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    *piCount = static_cast<int>(BuildCapabilities().size());
    *piSize = sizeof(VIDEO_STREAM_CONFIG_CAPS);
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::GetStreamCaps(int iIndex, AM_MEDIA_TYPE** ppmt, BYTE* pSCC) {
    if (!ppmt || !pSCC) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    const auto caps = BuildCapabilities();
    if (iIndex < 0 || static_cast<size_t>(iIndex) >= caps.size()) {
        return S_FALSE;
    }
    const auto& fmt = caps[static_cast<size_t>(iIndex)];
    AM_MEDIA_TYPE mt{};
    FillMediaType(&mt, fmt);
    *ppmt = AllocCopyMediaType(&mt);
    FreeMediaTypeData(&mt);
    if (!*ppmt) return E_OUTOFMEMORY;

    auto* vscc = reinterpret_cast<VIDEO_STREAM_CONFIG_CAPS*>(pSCC);
    std::memset(vscc, 0, sizeof(VIDEO_STREAM_CONFIG_CAPS));
    vscc->guid = FORMAT_VideoInfo;
    vscc->VideoStandard = AnalogVideo_None;
    vscc->InputSize = { static_cast<LONG>(fmt.width), static_cast<LONG>(fmt.height) };
    vscc->MinCroppingSize = vscc->InputSize;
    vscc->MaxCroppingSize = vscc->InputSize;
    vscc->CropGranularityX = 1;
    vscc->CropGranularityY = 1;
    vscc->MinOutputSize = vscc->InputSize;
    vscc->MaxOutputSize = vscc->InputSize;
    vscc->OutputGranularityX = 2;
    vscc->OutputGranularityY = 2;
    vscc->MinFrameInterval = UNITS_PER_SEC / 60;
    vscc->MaxFrameInterval = UNITS_PER_SEC / 10;
    vscc->MinBitsPerSecond = static_cast<LONG>(CalcImageSizeBytes(fmt.subtype, fmt.width, fmt.height) * 10u * 8u);
    vscc->MaxBitsPerSecond = static_cast<LONG>(CalcImageSizeBytes(fmt.subtype, fmt.width, fmt.height) * 60u * 8u);
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::Set(REFGUID, DWORD, LPVOID, DWORD, LPVOID, DWORD) {
    return E_NOTIMPL;
}

IFACEMETHODIMP WindPulseDsPin::Get(
    REFGUID guidPropSet,
    DWORD dwPropID,
    LPVOID,
    DWORD,
    LPVOID pPropData,
    DWORD cbPropData,
    DWORD* pcbReturned
) {
    if (guidPropSet != AMPROPSETID_Pin || dwPropID != AMPROPERTY_PIN_CATEGORY) {
        return E_PROP_SET_UNSUPPORTED;
    }
    if (pcbReturned) *pcbReturned = sizeof(GUID);
    if (!pPropData) return S_OK;
    if (cbPropData < sizeof(GUID)) return E_UNEXPECTED;
    *reinterpret_cast<GUID*>(pPropData) = PIN_CATEGORY_CAPTURE;
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::QuerySupported(REFGUID guidPropSet, DWORD dwPropID, DWORD* pTypeSupport) {
    if (guidPropSet != AMPROPSETID_Pin || dwPropID != AMPROPERTY_PIN_CATEGORY) {
        return E_PROP_SET_UNSUPPORTED;
    }
    if (pTypeSupport) *pTypeSupport = KSPROPERTY_SUPPORT_GET;
    return S_OK;
}

IFACEMETHODIMP WindPulseDsPin::GetLatency(REFERENCE_TIME* prtLatency) {
    if (!prtLatency) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    *prtLatency = UNITS_PER_SEC / (std::max)(1u, m_activeFmt.fps);
    return S_OK;
}

HRESULT WindPulseDsPin::OnPause() {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (!m_connectedPin || !m_allocator) return S_OK;
    return m_allocator->Commit();
}

HRESULT WindPulseDsPin::OnRun(REFERENCE_TIME tStart) {
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        m_streamStart = tStart;
        if (m_running.load(std::memory_order_acquire)) return S_OK;
        if (!m_connectedPin || !m_inputPin || !m_allocator) return S_OK;
        const HRESULT hr = m_allocator->Commit();
        if (FAILED(hr) && hr != VFW_E_ALREADY_COMMITTED) return hr;
        m_frameSource.NotifyConsumerState(true, m_activeFmt.width, m_activeFmt.height, m_activeFmt.fps);
        m_stopWorker.store(false, std::memory_order_release);
        m_running.store(true, std::memory_order_release);
    }
    m_workerThread = std::thread([this]() { WorkerLoop(); });
    return S_OK;
}

HRESULT WindPulseDsPin::OnStop() {
    m_stopWorker.store(true, std::memory_order_release);
    if (m_workerThread.joinable()) {
        m_workerThread.join();
    }
    m_running.store(false, std::memory_order_release);
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_allocator) {
        m_allocator->Decommit();
    }
    m_frameSource.NotifyConsumerState(false, 0, 0, 0);
    return S_OK;
}

void WindPulseDsPin::WorkerLoop() {
    const HRESULT comHr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    const bool comOk = SUCCEEDED(comHr);

    uint64_t frameIndex = 0;
    uint64_t lastDeliveredWc = m_frameSource.PeekWriteCounter();
    ULONGLONG nextTickMs = GetTickCount64();
    std::vector<uint8_t> nv12Scratch;

    while (!m_stopWorker.load(std::memory_order_acquire)) {
        FormatEntry fmt{};
        Microsoft::WRL::ComPtr<IMemAllocator> allocator;
        Microsoft::WRL::ComPtr<IMemInputPin> inputPin;
        {
            std::lock_guard<std::mutex> lock(m_mutex);
            fmt = m_activeFmt;
            allocator = m_allocator;
            inputPin = m_inputPin;
        }
        if (!allocator || !inputPin) break;

        const uint32_t fps = (std::max)(1u, fmt.fps);
        const ULONGLONG intervalMs = (std::max<ULONGLONG>)(8, 1000ULL / fps);

        // Adaptive phase-locked wait for producer writes or scheduled standby frame cadence.
        for (;;) {
            if (m_stopWorker.load(std::memory_order_acquire)) break;
            const uint64_t wc = m_frameSource.PeekWriteCounter();
            if (wc != lastDeliveredWc) {
                lastDeliveredWc = wc;
                nextTickMs = GetTickCount64() + intervalMs;
                break;
            }
            const ULONGLONG now = GetTickCount64();
            if (now >= nextTickMs) {
                nextTickMs = now + intervalMs;
                break;
            }
            const ULONGLONG rem = nextTickMs - now;
            Sleep(static_cast<DWORD>(wc == 0 ? (std::min<ULONGLONG>)(rem, intervalMs) : (std::min<ULONGLONG>)(rem, 4ULL)));
        }

        if (m_stopWorker.load(std::memory_order_acquire)) break;

        Microsoft::WRL::ComPtr<IMediaSample> sample;
        const HRESULT bufHr = allocator->GetBuffer(sample.GetAddressOf(), nullptr, nullptr, 0);
        if (FAILED(bufHr) || !sample) {
            Sleep(4);
            continue;
        }

        BYTE* dstPtr = nullptr;
        if (FAILED(sample->GetPointer(&dstPtr)) || !dstPtr) continue;
        const long capacity = sample->GetSize();
        const uint32_t neededBytes = CalcImageSizeBytes(fmt.subtype, fmt.width, fmt.height);
        if (capacity < static_cast<long>(neededBytes)) continue;

        const uint32_t nv12Bytes = fmt.width * fmt.height * 3u / 2u;
        if (fmt.subtype == WINDSPULSE_MEDIASUBTYPE_NV12) {
            m_frameSource.ReadOrGenerateNv12(fmt.width, fmt.height, frameIndex, dstPtr, static_cast<uint32_t>(capacity));
        } else {
            if (nv12Scratch.size() != nv12Bytes) nv12Scratch.resize(nv12Bytes);
            m_frameSource.ReadOrGenerateNv12(fmt.width, fmt.height, frameIndex, nv12Scratch.data(), nv12Bytes);
            if (fmt.subtype == MEDIASUBTYPE_YUY2) {
                ConvertNv12ToYuy2(nv12Scratch.data(), fmt.width, fmt.height, dstPtr);
            } else {
                const uint32_t rgbStride = ((fmt.width * 3u + 3u) & ~3u);
                ConvertNv12ToRgb24(nv12Scratch.data(), fmt.width, fmt.height, dstPtr, rgbStride, fmt.topDown);
            }
        }

        sample->SetActualDataLength(static_cast<long>(neededBytes));
        sample->SetSyncPoint(TRUE);
        sample->SetPreroll(FALSE);
        sample->SetDiscontinuity(frameIndex == 0 ? TRUE : FALSE);

        const REFERENCE_TIME frameDur = UNITS_PER_SEC / fps;
        REFERENCE_TIME t0 = static_cast<REFERENCE_TIME>(frameIndex) * frameDur;
        REFERENCE_TIME t1 = t0 + frameDur;
        sample->SetTime(&t0, &t1);

        const HRESULT rxHr = inputPin->Receive(sample.Get());
        if (FAILED(rxHr) || rxHr == S_FALSE) {
            // Downstream paused/stopped
            if (rxHr != S_FALSE) Sleep(8);
        }
        ++frameIndex;
    }

    if (comOk) CoUninitialize();
}

class WindPulseDsClassFactory final : public IClassFactory {
public:
    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (riid == IID_IUnknown || riid == IID_IClassFactory) {
            *ppv = static_cast<IClassFactory*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }

    IFACEMETHODIMP_(ULONG) AddRef() override {
        return m_refCount.fetch_add(1, std::memory_order_relaxed) + 1;
    }

    IFACEMETHODIMP_(ULONG) Release() override {
        const ULONG refs = m_refCount.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (refs == 0) delete this;
        return refs;
    }

    IFACEMETHODIMP CreateInstance(IUnknown* pUnkOuter, REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (pUnkOuter) return CLASS_E_NOAGGREGATION;

        auto* filter = new (std::nothrow) WindPulseDsFilter();
        if (!filter) return E_OUTOFMEMORY;

        const HRESULT hr = filter->QueryInterface(riid, ppv);
        filter->Release();
        return hr;
    }

    IFACEMETHODIMP LockServer(BOOL fLock) override {
        if (fLock) g_serverLocks.fetch_add(1, std::memory_order_relaxed);
        else g_serverLocks.fetch_sub(1, std::memory_order_relaxed);
        return S_OK;
    }

private:
    std::atomic<ULONG> m_refCount{ 1 };
};

HRESULT WriteRegString(HKEY root, const wchar_t* subkey, const wchar_t* valueName, const wchar_t* data) {
    HKEY hKey = nullptr;
    const LONG rc = RegCreateKeyExW(root, subkey, 0, nullptr, REG_OPTION_NON_VOLATILE, KEY_WRITE, nullptr, &hKey, nullptr);
    if (rc != ERROR_SUCCESS) return HRESULT_FROM_WIN32(rc);
    const DWORD cbData = static_cast<DWORD>((wcslen(data) + 1) * sizeof(wchar_t));
    const LONG setRc = RegSetValueExW(hKey, valueName, 0, REG_SZ, reinterpret_cast<const BYTE*>(data), cbData);
    RegCloseKey(hKey);
    return (setRc == ERROR_SUCCESS) ? S_OK : HRESULT_FROM_WIN32(setRc);
}

} // namespace

BOOL APIENTRY DllMain(HMODULE hModule, DWORD reason, LPVOID /*lpReserved*/) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_hModule = hModule;
        DisableThreadLibraryCalls(hModule);
    }
    return TRUE;
}

STDAPI DllCanUnloadNow() {
    return (g_serverLocks.load(std::memory_order_acquire) == 0 &&
            g_activeObjects.load(std::memory_order_acquire) == 0)
        ? S_OK
        : S_FALSE;
}

STDAPI DllGetClassObject(REFCLSID rclsid, REFIID riid, LPVOID* ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;
    if (rclsid != CLSID_WindPulseDirectShowCam) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    auto* factory = new (std::nothrow) WindPulseDsClassFactory();
    if (!factory) return E_OUTOFMEMORY;
    const HRESULT hr = factory->QueryInterface(riid, ppv);
    factory->Release();
    return hr;
}

STDAPI DllRegisterServer() {
    wchar_t modulePath[MAX_PATH]{};
    const DWORD len = GetModuleFileNameW(g_hModule, modulePath, MAX_PATH);
    if (len == 0 || len >= MAX_PATH) {
        return HRESULT_FROM_WIN32(GetLastError());
    }

    const std::wstring clsidKey = std::wstring(L"SOFTWARE\\Classes\\CLSID\\") + WINDSPULSE_DS_CLSID_STR;
    const std::wstring inprocKey = clsidKey + L"\\InprocServer32";

    HRESULT hr = WriteRegString(HKEY_LOCAL_MACHINE, clsidKey.c_str(), nullptr, WINDSPULSE_FRIENDLY_NAME);
    if (FAILED(hr)) return hr;

    hr = WriteRegString(HKEY_LOCAL_MACHINE, inprocKey.c_str(), nullptr, modulePath);
    if (FAILED(hr)) return hr;

    hr = WriteRegString(HKEY_LOCAL_MACHINE, inprocKey.c_str(), L"ThreadingModel", L"Both");
    if (FAILED(hr)) return hr;

    const HRESULT comHr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    const bool needUninit = SUCCEEDED(comHr);

    Microsoft::WRL::ComPtr<IFilterMapper2> mapper;
    hr = CoCreateInstance(
        CLSID_FilterMapper2,
        nullptr,
        CLSCTX_INPROC_SERVER,
        IID_IFilterMapper2,
        reinterpret_cast<void**>(mapper.GetAddressOf())
    );
    if (SUCCEEDED(hr) && mapper) {
        const REGPINTYPES pinTypes[] = {
            { &MEDIATYPE_Video, &MEDIASUBTYPE_YUY2 },
            { &MEDIATYPE_Video, &MEDIASUBTYPE_RGB24 },
            { &MEDIATYPE_Video, &WINDSPULSE_MEDIASUBTYPE_NV12 },
        };
        REGFILTERPINS pinReg{};
        pinReg.strName = const_cast<LPWSTR>(L"Capture");
        pinReg.bRendered = FALSE;
        pinReg.bOutput = TRUE;
        pinReg.bZero = FALSE;
        pinReg.bMany = FALSE;
        pinReg.clsConnectsToFilter = nullptr;
        pinReg.strConnectsToPin = nullptr;
        pinReg.nMediaTypes = 3;
        pinReg.lpMediaType = pinTypes;

        REGFILTER2 rf2{};
        rf2.dwVersion = 1;
        rf2.dwMerit = MERIT_DO_NOT_USE;
        rf2.cPins = 1;
        rf2.rgPins = &pinReg;

        hr = mapper->RegisterFilter(
            CLSID_WindPulseDirectShowCam,
            WINDSPULSE_FRIENDLY_NAME,
            nullptr,
            &CLSID_VideoInputDeviceCategory,
            WINDSPULSE_FRIENDLY_NAME,
            &rf2
        );
    }

    if (needUninit) CoUninitialize();
    return hr;
}

STDAPI DllUnregisterServer() {
    const HRESULT comHr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    const bool needUninit = SUCCEEDED(comHr);

    Microsoft::WRL::ComPtr<IFilterMapper2> mapper;
    if (SUCCEEDED(CoCreateInstance(
            CLSID_FilterMapper2,
            nullptr,
            CLSCTX_INPROC_SERVER,
            IID_IFilterMapper2,
            reinterpret_cast<void**>(mapper.GetAddressOf())
        )) && mapper) {
        (void)mapper->UnregisterFilter(
            &CLSID_VideoInputDeviceCategory,
            WINDSPULSE_FRIENDLY_NAME,
            CLSID_WindPulseDirectShowCam
        );
    }
    if (needUninit) CoUninitialize();

    const std::wstring clsidKey = std::wstring(L"SOFTWARE\\Classes\\CLSID\\") + WINDSPULSE_DS_CLSID_STR;
    const LSTATUS st = SHDeleteKeyW(HKEY_LOCAL_MACHINE, clsidKey.c_str());
    if (st == ERROR_SUCCESS || st == ERROR_FILE_NOT_FOUND) {
        return S_OK;
    }
    return HRESULT_FROM_WIN32(st);
}
