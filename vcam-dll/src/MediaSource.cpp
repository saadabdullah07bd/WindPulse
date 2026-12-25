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

HRESULT WindPulseMediaSource::Initialize(IMFAttributes* pActivateAttrs) {
    std::lock_guard<std::mutex> lock(m_mutex);

    HRESULT hr = MFCreateEventQueue(&m_eventQueue);
    if (FAILED(hr)) return hr;

    hr = MFCreateAttributes(&m_sourceAttributes, 8);
    if (FAILED(hr)) return hr;
    if (pActivateAttrs) {
        (void)pActivateAttrs->CopyAllItems(m_sourceAttributes.Get());
    }

    Microsoft::WRL::ComPtr<IMFSensorProfileCollection> profileCollection;
    hr = MFCreateSensorProfileCollection(&profileCollection);
    if (SUCCEEDED(hr) && profileCollection) {
        Microsoft::WRL::ComPtr<IMFSensorProfile> legacyProfile;
        if (SUCCEEDED(MFCreateSensorProfile(KSCAMERAPROFILE_Legacy, 0, nullptr, &legacyProfile)) && legacyProfile) {
            (void)legacyProfile->AddProfileFilter(0, L"((RES==;FRT<=30,1;SUT==))");
            (void)profileCollection->AddProfile(legacyProfile.Get());
        }
        Microsoft::WRL::ComPtr<IMFSensorProfile> hfrProfile;
        if (SUCCEEDED(MFCreateSensorProfile(KSCAMERAPROFILE_HighFrameRate, 0, nullptr, &hfrProfile)) && hfrProfile) {
            (void)hfrProfile->AddProfileFilter(0, L"((RES==;FRT>=60,1;SUT==))");
            (void)profileCollection->AddProfile(hfrProfile.Get());
        }
        (void)m_sourceAttributes->SetUnknown(MF_DEVICEMFT_SENSORPROFILE_COLLECTION, profileCollection.Get());
    }

    hr = MFCreateAttributes(&m_streamAttributes, 6);
    if (FAILED(hr)) return hr;
    m_streamAttributes->SetUINT32(MF_DEVICESTREAM_STREAM_ID, 0);
    m_streamAttributes->SetGUID(MF_DEVICESTREAM_STREAM_CATEGORY, PINNAME_VIDEO_CAPTURE);
    m_streamAttributes->SetUINT32(MF_DEVICESTREAM_FRAMESERVER_SHARED, TRUE);
    m_streamAttributes->SetUINT32(MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, MFFrameSourceTypes_Color);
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
    Microsoft::WRL::ComPtr<IMFMediaType> selectedMediaType;
    BOOL selected = FALSE;
    bool sendNewStream = false;

    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        if (!pPresentationDescriptor) return E_INVALIDARG;

        DWORD count = 0;
        HRESULT hr = pPresentationDescriptor->GetStreamDescriptorCount(&count);
        if (FAILED(hr) || count == 0) return E_INVALIDARG;

        Microsoft::WRL::ComPtr<IMFStreamDescriptor> sd;
        hr = pPresentationDescriptor->GetStreamDescriptorByIndex(0, &selected, &sd);
        if (FAILED(hr)) return hr;

        if (selected && sd) {
            Microsoft::WRL::ComPtr<IMFMediaTypeHandler> handler;
            if (SUCCEEDED(sd->GetMediaTypeHandler(&handler)) && handler) {
                (void)handler->GetCurrentMediaType(&selectedMediaType);
            }
            if (m_presDesc) {
                (void)m_presDesc->SelectStream(0);
            }
        } else if (m_presDesc) {
            (void)m_presDesc->DeselectStream(0);
        }

        stream = m_stream;
        queue = m_eventQueue;
        if (selected && !m_streamCreatedEventSent) {
            m_streamCreatedEventSent = true;
            sendNewStream = true;
        }
    }

    PROPVARIANT startTime;
    PropVariantInit(&startTime);
    const PROPVARIANT* effectiveStart = pvarStartPosition;
    if (!effectiveStart || effectiveStart->vt == VT_EMPTY) {
        startTime.vt = VT_I8;
        startTime.hVal.QuadPart = MFGetSystemTime();
        effectiveStart = &startTime;
    }

    if (selected) {
        HRESULT hr = queue->QueueEventParamUnk(
            sendNewStream ? MENewStream : MEUpdatedStream,
            GUID_NULL,
            S_OK,
            static_cast<IMFMediaStream*>(stream.Get())
        );
        if (FAILED(hr)) return hr;

        hr = stream->Start(selectedMediaType.Get(), effectiveStart, true);
        if (FAILED(hr)) return hr;
    } else if (stream) {
        (void)stream->Stop(false);
    }

    return queue->QueueEventParamVar(MESourceStarted, GUID_NULL, S_OK, effectiveStart);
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
        stream->Stop(true);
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

IFACEMETHODIMP WindPulseMediaSource::SetD3DManager(IUnknown* pManager) {
    Microsoft::WRL::ComPtr<WindPulseMediaStream> stream;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        stream = m_stream;
    }
    return stream ? stream->SetD3DManager(pManager) : S_OK;
}

IFACEMETHODIMP WindPulseMediaSource::SetDefaultAllocator(DWORD dwOutputStreamID, IUnknown* pAllocator) {
    if (dwOutputStreamID != 0) return MF_E_INVALIDSTREAMNUMBER;
    Microsoft::WRL::ComPtr<WindPulseMediaStream> stream;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (m_isShutdown) return MF_E_SHUTDOWN;
        stream = m_stream;
    }
    return stream ? stream->SetSampleAllocator(pAllocator) : MF_E_SHUTDOWN;
}

IFACEMETHODIMP WindPulseMediaSource::GetAllocatorUsage(
    DWORD dwOutputStreamID,
    DWORD* pdwInputStreamID,
    MFSampleAllocatorUsage* peUsage
) {
    if (dwOutputStreamID != 0) return MF_E_INVALIDSTREAMNUMBER;
    if (pdwInputStreamID) *pdwInputStreamID = dwOutputStreamID;
    if (!peUsage) return E_POINTER;
    *peUsage = MFSampleAllocatorUsage_UsesProvidedAllocator;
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
