#include "MediaSource.h"
#include "guid.h"

#include <ks.h>
#include <ksmedia.h>
#include <mferror.h>
#include <mfvirtualcamera.h>

WindPulseMediaSource::WindPulseMediaSource() = default;

WindPulseMediaSource::~WindPulseMediaSource() {
    Shutdown();
}

HRESULT WindPulseMediaSource::Initialize() {
    std::lock_guard<std::mutex> lock(m_mutex);

    HRESULT hr = MFCreateEventQueue(&m_eventQueue);
    if (FAILED(hr)) return hr;

    hr = MFCreateAttributes(&m_sourceAttributes, 4);
    if (FAILED(hr)) return hr;
    m_sourceAttributes->SetUINT32(MF_VIRTUALCAMERA_PROVIDE_ASSOCIATED_CAMERA_SOURCES, FALSE);

    hr = MFCreateAttributes(&m_streamAttributes, 4);
    if (FAILED(hr)) return hr;
    m_streamAttributes->SetUINT32(MF_DEVICESTREAM_STREAM_ID, 0);
    m_streamAttributes->SetGUID(MF_DEVICESTREAM_STREAM_CATEGORY, PINNAME_VIDEO_CAPTURE);
    m_streamAttributes->SetUINT32(MF_DEVICESTREAM_FRAMESERVER_SHARED, TRUE);
    m_streamAttributes->SetUINT32(MF_DEVICESTREAM_MAX_FRAME_BUFFERS, 3);

    Microsoft::WRL::ComPtr<WindPulseMediaStream> stream;
    stream.Attach(new (std::nothrow) WindPulseMediaStream(this, 0));
    if (!stream) return E_OUTOFMEMORY;

    hr = stream->Initialize();
    if (FAILED(hr)) return hr;
    m_stream = stream;

    Microsoft::WRL::ComPtr<IMFStreamDescriptor> sd;
    hr = m_stream->GetStreamDescriptor(&sd);
    if (FAILED(hr)) return hr;

    IMFStreamDescriptor* sds[1] = { sd.Get() };
    hr = MFCreatePresentationDescriptor(1, sds, &m_presDesc);
    if (FAILED(hr)) return hr;

    hr = m_presDesc->SelectStream(0);
    if (FAILED(hr)) return hr;

    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;

    if (riid == IID_IUnknown || riid == IID_IMFMediaEventGenerator || riid == IID_IMFMediaSource || riid == IID_IMFMediaSourceEx) {
        *ppv = static_cast<IMFMediaSourceEx*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == IID_IMFSampleAllocatorControl) {
        *ppv = static_cast<IMFSampleAllocatorControl*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == IID_IMFGetService) {
        *ppv = static_cast<IMFGetService*>(this);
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

IFACEMETHODIMP_(ULONG) WindPulseMediaSource::AddRef() {
    return m_refCount.fetch_add(1, std::memory_order_relaxed) + 1;
}

IFACEMETHODIMP_(ULONG) WindPulseMediaSource::Release() {
    const ULONG refs = m_refCount.fetch_sub(1, std::memory_order_acq_rel) - 1;
    if (refs == 0) {
        delete this;
    }
    return refs;
}

IFACEMETHODIMP WindPulseMediaSource::GetEvent(DWORD dwFlags, IMFMediaEvent** ppEvent) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->GetEvent(dwFlags, ppEvent);
}

IFACEMETHODIMP WindPulseMediaSource::BeginGetEvent(IMFAsyncCallback* pCallback, IUnknown* punkState) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->BeginGetEvent(pCallback, punkState);
}

IFACEMETHODIMP WindPulseMediaSource::EndGetEvent(IMFAsyncResult* pResult, IMFMediaEvent** ppEvent) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->EndGetEvent(pResult, ppEvent);
}

IFACEMETHODIMP WindPulseMediaSource::QueueEvent(
    MediaEventType met,
    REFGUID guidExtendedType,
    HRESULT hrStatus,
    const PROPVARIANT* pvValue
) {
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_eventQueue->QueueEventParamVar(met, guidExtendedType, hrStatus, pvValue);
}

IFACEMETHODIMP WindPulseMediaSource::GetCharacteristics(DWORD* pdwCharacteristics) {
    if (!pdwCharacteristics) return E_POINTER;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    *pdwCharacteristics = MFMEDIASOURCE_IS_LIVE;
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::CreatePresentationDescriptor(IMFPresentationDescriptor** ppPresentationDescriptor) {
    if (!ppPresentationDescriptor) return E_POINTER;
    *ppPresentationDescriptor = nullptr;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    return m_presDesc->Clone(ppPresentationDescriptor);
}

IFACEMETHODIMP WindPulseMediaSource::Start(
    IMFPresentationDescriptor* pPresentationDescriptor,
    const GUID* pguidTimeFormat,
    const PROPVARIANT* pvarStartPosition
) {
    if (pguidTimeFormat && *pguidTimeFormat != GUID_NULL) {
        return MF_E_UNSUPPORTED_TIME_FORMAT;
    }

    Microsoft::WRL::ComPtr<WindPulseMediaStream> stream;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    bool sendNewStream = false;

    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        if (!pPresentationDescriptor) return E_INVALIDARG;

        DWORD count = 0;
        HRESULT hr = pPresentationDescriptor->GetStreamDescriptorCount(&count);
        if (FAILED(hr) || count == 0) return E_INVALIDARG;

        BOOL selected = FALSE;
        Microsoft::WRL::ComPtr<IMFStreamDescriptor> sd;
        hr = pPresentationDescriptor->GetStreamDescriptorByIndex(0, &selected, &sd);
        if (FAILED(hr)) return hr;

        stream = m_stream;
        queue = m_eventQueue;
        if (!m_streamCreatedEventSent) {
            m_streamCreatedEventSent = true;
            sendNewStream = true;
        }
    }

    HRESULT hr = queue->QueueEventParamVar(MESourceStarted, GUID_NULL, S_OK, pvarStartPosition);
    if (FAILED(hr)) return hr;

    if (sendNewStream) {
        hr = queue->QueueEventParamUnk(MENewStream, GUID_NULL, S_OK, static_cast<IMFMediaStream*>(stream.Get()));
    } else {
        hr = queue->QueueEventParamUnk(MEUpdatedStream, GUID_NULL, S_OK, static_cast<IMFMediaStream*>(stream.Get()));
    }
    if (FAILED(hr)) return hr;

    return stream->Start(pvarStartPosition);
}

IFACEMETHODIMP WindPulseMediaSource::Stop() {
    Microsoft::WRL::ComPtr<WindPulseMediaStream> stream;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        stream = m_stream;
        queue = m_eventQueue;
    }

    if (stream) {
        stream->Stop();
    }
    return queue->QueueEventParamVar(MESourceStopped, GUID_NULL, S_OK, nullptr);
}

IFACEMETHODIMP WindPulseMediaSource::Pause() {
    Microsoft::WRL::ComPtr<WindPulseMediaStream> stream;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        stream = m_stream;
        queue = m_eventQueue;
    }

    if (stream) {
        stream->Pause();
    }
    return queue->QueueEventParamVar(MESourcePaused, GUID_NULL, S_OK, nullptr);
}

IFACEMETHODIMP WindPulseMediaSource::Shutdown() {
    Microsoft::WRL::ComPtr<WindPulseMediaStream> stream;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> queue;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return S_OK;
        m_isShutdown = true;
        stream = std::move(m_stream);
        queue = std::move(m_eventQueue);
    }

    if (stream) {
        stream->Shutdown();
    }
    if (queue) {
        queue->Shutdown();
    }
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::GetSourceAttributes(IMFAttributes** ppAttributes) {
    if (!ppAttributes) return E_POINTER;
    *ppAttributes = nullptr;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    *ppAttributes = m_sourceAttributes.Get();
    (*ppAttributes)->AddRef();
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::GetStreamAttributes(DWORD dwStreamIdentifier, IMFAttributes** ppAttributes) {
    if (!ppAttributes) return E_POINTER;
    *ppAttributes = nullptr;
    if (dwStreamIdentifier != 0) return MF_E_INVALIDSTREAMNUMBER;
    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_isShutdown) return MF_E_SHUTDOWN;
    *ppAttributes = m_streamAttributes.Get();
    (*ppAttributes)->AddRef();
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::SetD3DManager(IUnknown* /*pManager*/) {
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::SetDefaultAllocator(DWORD dwOutputStreamID, IUnknown* /*pAllocator*/) {
    if (dwOutputStreamID != 0) return MF_E_INVALIDSTREAMNUMBER;
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::GetAllocatorUsage(
    DWORD dwOutputStreamID,
    DWORD* pdwInputStreamID,
    MFSampleAllocatorUsage* peUsage
) {
    if (dwOutputStreamID != 0) return MF_E_INVALIDSTREAMNUMBER;
    if (pdwInputStreamID) *pdwInputStreamID = 0;
    if (!peUsage) return E_POINTER;
    *peUsage = MFSampleAllocatorUsage_UsesCustomAllocator;
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::GetService(REFGUID guidService, REFIID riid, LPVOID* ppvObject) {
    if (!ppvObject) return E_POINTER;
    *ppvObject = nullptr;
    if (guidService == MF_MEDIASOURCE_SERVICE || guidService == GUID_NULL) {
        return QueryInterface(riid, ppvObject);
    }
    return MF_E_UNSUPPORTED_SERVICE;
}

IFACEMETHODIMP WindPulseMediaSource::KsProperty(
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

IFACEMETHODIMP WindPulseMediaSource::KsMethod(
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

IFACEMETHODIMP WindPulseMediaSource::KsEvent(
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
