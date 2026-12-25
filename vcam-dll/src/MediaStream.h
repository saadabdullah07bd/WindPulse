#pragma once

#include <mfapi.h>
#include <mfidl.h>
#include <mfobjects.h>
#include <ks.h>
#include <ksproxy.h>
#include <wrl/client.h>

#include <atomic>
#include <condition_variable>
#include <memory>
#include <mutex>
#include <queue>
#include <thread>
#include <vector>

#include "SharedFrameSource.h"

class WindPulseMediaSource;

class WindPulseMediaStream final
    : public IMFMediaStream2
    , public IMFMediaTypeHandler
    , public IKsControl {
public:
    WindPulseMediaStream(WindPulseMediaSource* parent, DWORD streamId);
    ~WindPulseMediaStream();

    HRESULT Initialize();

    // IUnknown
    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override;
    IFACEMETHODIMP_(ULONG) AddRef() override;
    IFACEMETHODIMP_(ULONG) Release() override;

    // IMFMediaEventGenerator
    IFACEMETHODIMP GetEvent(DWORD dwFlags, IMFMediaEvent** ppEvent) override;
    IFACEMETHODIMP BeginGetEvent(IMFAsyncCallback* pCallback, IUnknown* punkState) override;
    IFACEMETHODIMP EndGetEvent(IMFAsyncResult* pResult, IMFMediaEvent** ppEvent) override;
    IFACEMETHODIMP QueueEvent(MediaEventType met, REFGUID guidExtendedType, HRESULT hrStatus, const PROPVARIANT* pvValue) override;

    // IMFMediaStream
    IFACEMETHODIMP GetMediaSource(IMFMediaSource** ppMediaSource) override;
    IFACEMETHODIMP GetStreamDescriptor(IMFStreamDescriptor** ppStreamDescriptor) override;
    IFACEMETHODIMP RequestSample(IUnknown* pToken) override;

    // IMFMediaStream2
    IFACEMETHODIMP SetStreamState(MF_STREAM_STATE value) override;
    IFACEMETHODIMP GetStreamState(MF_STREAM_STATE* value) override;

    // IMFMediaTypeHandler
    IFACEMETHODIMP IsMediaTypeSupported(IMFMediaType* pMediaType, IMFMediaType** ppMediaType) override;
    IFACEMETHODIMP GetMediaTypeCount(DWORD* pdwTypeCount) override;
    IFACEMETHODIMP GetMediaTypeByIndex(DWORD dwIndex, IMFMediaType** ppType) override;
    IFACEMETHODIMP SetCurrentMediaType(IMFMediaType* pMediaType) override;
    IFACEMETHODIMP GetCurrentMediaType(IMFMediaType** ppMediaType) override;
    IFACEMETHODIMP GetMajorType(GUID* pguidMajorType) override;

    // IKsControl
    IFACEMETHODIMP KsProperty(PKSPROPERTY Property, ULONG PropertyLength, LPVOID PropertyData, ULONG DataLength, ULONG* BytesReturned) override;
    IFACEMETHODIMP KsMethod(PKSMETHOD Method, ULONG MethodLength, LPVOID MethodData, ULONG DataLength, ULONG* BytesReturned) override;
    IFACEMETHODIMP KsEvent(PKSEVENT Event, ULONG EventLength, LPVOID EventData, ULONG DataLength, ULONG* BytesReturned) override;

    // Lifecycle helpers called by MediaSource
    HRESULT Start(IMFMediaType* pMediaType, const PROPVARIANT* pvarStartPosition, bool sendEvent);
    HRESULT Stop(bool sendEvent);
    HRESULT Pause();
    HRESULT Shutdown();
    HRESULT SetSampleAllocator(IUnknown* pAllocator);
    HRESULT SetD3DManager(IUnknown* pManager);

private:
    struct FormatPreset {
        uint32_t width;
        uint32_t height;
        uint32_t fpsNum;
        uint32_t fpsDen;
    };

    HRESULT CreateNv12MediaType(const FormatPreset& fmt, IMFMediaType** ppType);
    HRESULT DeliverSample(IUnknown* pToken);
    void WorkerLoop();

    std::atomic<ULONG> m_refCount{ 1 };
    WindPulseMediaSource* m_parent = nullptr; // Weak raw ptr; AddRef held on GetMediaSource/Start
    DWORD m_streamId = 0;

    std::mutex m_mutex;
    bool m_isShutdown = false;
    MF_STREAM_STATE m_streamState = MF_STREAM_STATE_STOPPED;

    Microsoft::WRL::ComPtr<IMFMediaEventQueue> m_eventQueue;
    Microsoft::WRL::ComPtr<IMFStreamDescriptor> m_streamDesc;
    Microsoft::WRL::ComPtr<IMFMediaType> m_currentType;
    Microsoft::WRL::ComPtr<IMFVideoSampleAllocator> m_sampleAllocator;
    std::vector<Microsoft::WRL::ComPtr<IMFMediaType>> m_mediaTypes;
    std::vector<uint8_t> m_scratchNv12;

    uint32_t m_width = 1280;
    uint32_t m_height = 720;
    uint32_t m_fpsNum = 30;
    uint32_t m_fpsDen = 1;
    LONGLONG m_pts100ns = 0;
    uint64_t m_frameIndex = 0;

    std::queue<Microsoft::WRL::ComPtr<IUnknown>> m_pendingTokens;
    std::condition_variable m_workerCv;
    bool m_stopWorker = false;
    std::thread m_workerThread;

    SharedFrameSource m_frameSource;
};
