#include <windows.h>
#include <dshow.h>
#include <wrl/client.h>

#include <atomic>
#include <cstdio>
#include <cstring>

#include "guid.h"

namespace {

class TestSinkPin final : public IPin, public IMemInputPin {
public:
    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        *ppv = nullptr;
        if (riid == IID_IUnknown || riid == IID_IPin) {
            *ppv = static_cast<IPin*>(this);
            AddRef();
            return S_OK;
        }
        if (riid == IID_IMemInputPin) {
            *ppv = static_cast<IMemInputPin*>(this);
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }

    IFACEMETHODIMP_(ULONG) AddRef() override { return m_ref.fetch_add(1) + 1; }
    IFACEMETHODIMP_(ULONG) Release() override {
        ULONG r = m_ref.fetch_sub(1) - 1;
        if (r == 0) delete this;
        return r;
    }

    IFACEMETHODIMP Connect(IPin*, const AM_MEDIA_TYPE*) override { return E_NOTIMPL; }
    IFACEMETHODIMP ReceiveConnection(IPin* pConnector, const AM_MEDIA_TYPE* pmt) override {
        if (!pConnector || !pmt || pmt->majortype != MEDIATYPE_Video) return VFW_E_TYPE_NOT_ACCEPTED;
        m_connected = pConnector;
        return S_OK;
    }
    IFACEMETHODIMP Disconnect() override { m_connected.Reset(); return S_OK; }
    IFACEMETHODIMP ConnectedTo(IPin** pPin) override {
        if (!pPin) return E_POINTER;
        *pPin = m_connected.Get();
        if (*pPin) (*pPin)->AddRef();
        return *pPin ? S_OK : VFW_E_NOT_CONNECTED;
    }
    IFACEMETHODIMP ConnectionMediaType(AM_MEDIA_TYPE*) override { return E_NOTIMPL; }
    IFACEMETHODIMP QueryPinInfo(PIN_INFO* pInfo) override {
        if (!pInfo) return E_POINTER;
        pInfo->pFilter = nullptr;
        pInfo->dir = PINDIR_INPUT;
        wcscpy_s(pInfo->achName, L"In");
        return S_OK;
    }
    IFACEMETHODIMP QueryDirection(PIN_DIRECTION* pPinDir) override { *pPinDir = PINDIR_INPUT; return S_OK; }
    IFACEMETHODIMP QueryId(LPWSTR* Id) override {
        *Id = static_cast<LPWSTR>(CoTaskMemAlloc(8));
        wcscpy_s(*Id, 4, L"In");
        return S_OK;
    }
    IFACEMETHODIMP QueryAccept(const AM_MEDIA_TYPE* pmt) override {
        return (pmt && pmt->majortype == MEDIATYPE_Video) ? S_OK : S_FALSE;
    }
    IFACEMETHODIMP EnumMediaTypes(IEnumMediaTypes**) override { return E_NOTIMPL; }
    IFACEMETHODIMP QueryInternalConnections(IPin**, ULONG*) override { return E_NOTIMPL; }
    IFACEMETHODIMP EndOfStream() override { return S_OK; }
    IFACEMETHODIMP BeginFlush() override { return S_OK; }
    IFACEMETHODIMP EndFlush() override { return S_OK; }
    IFACEMETHODIMP NewSegment(REFERENCE_TIME, REFERENCE_TIME, double) override { return S_OK; }

    IFACEMETHODIMP GetAllocator(IMemAllocator** ppAlloc) override {
        if (!ppAlloc) return E_POINTER;
        *ppAlloc = m_alloc.Get();
        if (*ppAlloc) (*ppAlloc)->AddRef();
        return *ppAlloc ? S_OK : VFW_E_NO_ALLOCATOR;
    }
    IFACEMETHODIMP NotifyAllocator(IMemAllocator* pAlloc, BOOL) override {
        m_alloc = pAlloc;
        return S_OK;
    }
    IFACEMETHODIMP GetAllocatorRequirements(ALLOCATOR_PROPERTIES*) override { return E_NOTIMPL; }
    IFACEMETHODIMP Receive(IMediaSample* pSample) override {
        if (!pSample) return E_POINTER;
        const long len = pSample->GetActualDataLength();
        if (len > 0) {
            m_framesReceived.fetch_add(1);
            m_lastSampleSize.store(len);
        }
        return S_OK;
    }
    IFACEMETHODIMP ReceiveMultiple(IMediaSample** pSamples, long nSamples, long* nProcessed) override {
        long count = 0;
        for (long i = 0; i < nSamples; ++i) {
            if (SUCCEEDED(Receive(pSamples[i]))) ++count;
        }
        if (nProcessed) *nProcessed = count;
        return S_OK;
    }
    IFACEMETHODIMP ReceiveCanBlock() override { return S_FALSE; }

    int FramesReceived() const { return m_framesReceived.load(); }
    long LastSampleSize() const { return m_lastSampleSize.load(); }

private:
    std::atomic<ULONG> m_ref{ 1 };
    Microsoft::WRL::ComPtr<IPin> m_connected;
    Microsoft::WRL::ComPtr<IMemAllocator> m_alloc;
    std::atomic<int> m_framesReceived{ 0 };
    std::atomic<long> m_lastSampleSize{ 0 };
};

} // namespace

int main() {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    if (FAILED(hr)) {
        std::printf("CoInitializeEx failed: 0x%08X\n", static_cast<unsigned>(hr));
        return 1;
    }

    HMODULE mod = LoadLibraryW(L"windpulse_vcam_ds.dll");
    if (!mod) {
        std::printf("Failed to load windpulse_vcam_ds.dll\n");
        CoUninitialize();
        return 1;
    }

    using FnDllGetClassObject = HRESULT(STDAPICALLTYPE*)(REFCLSID, REFIID, LPVOID*);
    using FnDllCanUnloadNow = HRESULT(STDAPICALLTYPE*)();
    auto fnGetClassObj = reinterpret_cast<FnDllGetClassObject>(GetProcAddress(mod, "DllGetClassObject"));
    auto fnCanUnload = reinterpret_cast<FnDllCanUnloadNow>(GetProcAddress(mod, "DllCanUnloadNow"));
    if (!fnGetClassObj || !fnCanUnload) {
        std::printf("Missing COM exports\n");
        return 1;
    }

    {
        Microsoft::WRL::ComPtr<IClassFactory> factory;
        hr = fnGetClassObj(CLSID_WindPulseDirectShowCam, IID_IClassFactory, reinterpret_cast<void**>(factory.GetAddressOf()));
        if (FAILED(hr) || !factory) {
            std::printf("DllGetClassObject failed: 0x%08X\n", static_cast<unsigned>(hr));
            return 1;
        }

        Microsoft::WRL::ComPtr<IBaseFilter> filter;
        hr = factory->CreateInstance(nullptr, IID_IBaseFilter, reinterpret_cast<void**>(filter.GetAddressOf()));
        if (FAILED(hr) || !filter) {
            std::printf("CreateInstance(IBaseFilter) failed: 0x%08X\n", static_cast<unsigned>(hr));
            return 1;
        }

        Microsoft::WRL::ComPtr<IAMFilterMiscFlags> misc;
        if (FAILED(filter.As(&misc)) || (misc->GetMiscFlags() & AM_FILTER_MISC_FLAGS_IS_SOURCE) == 0) {
            std::printf("IAMFilterMiscFlags check failed\n");
            return 1;
        }

        Microsoft::WRL::ComPtr<IEnumPins> enumPins;
        if (FAILED(filter->EnumPins(enumPins.GetAddressOf()))) return 1;
        Microsoft::WRL::ComPtr<IPin> outPin;
        ULONG fetched = 0;
        if (enumPins->Next(1, outPin.GetAddressOf(), &fetched) != S_OK || fetched != 1) {
            std::printf("Pin enumeration failed\n");
            return 1;
        }

        Microsoft::WRL::ComPtr<IAMStreamConfig> sc;
        if (FAILED(outPin.As(&sc))) return 1;
        int capCount = 0, capSize = 0;
        if (FAILED(sc->GetNumberOfCapabilities(&capCount, &capSize)) || capCount < 3) {
            std::printf("GetNumberOfCapabilities failed: %d\n", capCount);
            return 1;
        }

        Microsoft::WRL::ComPtr<IKsPropertySet> ks;
        GUID cat = GUID_NULL;
        DWORD cb = 0;
        if (FAILED(outPin.As(&ks)) ||
            FAILED(ks->Get(AMPROPSETID_Pin, AMPROPERTY_PIN_CATEGORY, nullptr, 0, &cat, sizeof(cat), &cb)) ||
            cat != PIN_CATEGORY_CAPTURE) {
            std::printf("PIN_CATEGORY_CAPTURE check failed\n");
            return 1;
        }

        Microsoft::WRL::ComPtr<TestSinkPin> sink;
        sink.Attach(new TestSinkPin());
        hr = outPin->Connect(sink.Get(), nullptr);
        if (FAILED(hr)) {
            std::printf("Pin Connect failed: 0x%08X\n", static_cast<unsigned>(hr));
            return 1;
        }

        hr = filter->Pause();
        if (FAILED(hr)) return 1;
        hr = filter->Run(0);
        if (FAILED(hr)) return 1;

        for (int i = 0; i < 60 && sink->FramesReceived() < 5; ++i) {
            Sleep(25);
        }

        filter->Stop();
        outPin->Disconnect();
        sink->Disconnect();

        std::printf("DS_TEST_OK caps=%d frames=%d last_bytes=%ld\n",
            capCount, sink->FramesReceived(), sink->LastSampleSize());
        if (sink->FramesReceived() < 5 || sink->LastSampleSize() <= 0) {
            return 1;
        }
    }

    if (fnCanUnload() != S_OK) {
        std::printf("DllCanUnloadNow returned S_FALSE (leak detected)\n");
        return 1;
    }

    FreeLibrary(mod);
    CoUninitialize();
    return 0;
}
