#include "MediaSourceActivate.h"

#include <mftransform.h>
#include <mfvirtualcamera.h>
#include <new>

#include "guid.h"

WindPulseMediaSourceActivate::WindPulseMediaSourceActivate() = default;

WindPulseMediaSourceActivate::~WindPulseMediaSourceActivate() {
    // Do NOT call ShutdownObject() on destruction: callers routinely Release()
    // the IMFActivate after ActivateObject() while keeping the IMFMediaSource alive.
    m_source.Reset();
}

HRESULT WindPulseMediaSourceActivate::Initialize() {
    HRESULT hr = MFCreateAttributes(&m_attrs, 8);
    if (FAILED(hr)) return hr;
    m_attrs->SetUINT32(MF_VIRTUALCAMERA_PROVIDE_ASSOCIATED_CAMERA_SOURCES, TRUE);
    m_attrs->SetGUID(MFT_TRANSFORM_CLSID_Attribute, CLSID_WindPulseVirtualCam);
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSourceActivate::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;

    if (riid == IID_IUnknown || riid == IID_IMFAttributes || riid == IID_IMFActivate) {
        *ppv = static_cast<IMFActivate*>(this);
        AddRef();
        return S_OK;
    }

    // Fallback: if caller requests IMFMediaSource/Ex directly on the CLSID
    if (riid == IID_IMFMediaSource || riid == IID_IMFMediaSourceEx || riid == IID_IMFMediaEventGenerator) {
        return ActivateObject(riid, ppv);
    }

    return E_NOINTERFACE;
}

IFACEMETHODIMP_(ULONG) WindPulseMediaSourceActivate::AddRef() {
    return m_refCount.fetch_add(1, std::memory_order_relaxed) + 1;
}

IFACEMETHODIMP_(ULONG) WindPulseMediaSourceActivate::Release() {
    const ULONG refs = m_refCount.fetch_sub(1, std::memory_order_acq_rel) - 1;
    if (refs == 0) {
        delete this;
    }
    return refs;
}

IFACEMETHODIMP WindPulseMediaSourceActivate::ActivateObject(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;

    std::lock_guard<std::mutex> lock(m_mutex);
    if (!m_source) {
        Microsoft::WRL::ComPtr<WindPulseMediaSource> src;
        src.Attach(new (std::nothrow) WindPulseMediaSource());
        if (!src) return E_OUTOFMEMORY;
        HRESULT hr = src->Initialize(m_attrs.Get());
        if (FAILED(hr)) return hr;
        m_source = src;
    }
    return m_source->QueryInterface(riid, ppv);
}

IFACEMETHODIMP WindPulseMediaSourceActivate::ShutdownObject() {
    Microsoft::WRL::ComPtr<WindPulseMediaSource> src;
    {
        std::lock_guard<std::mutex> lock(m_mutex);
        src = std::move(m_source);
    }
    if (src) {
        src->Shutdown();
    }
    return S_OK;
}

IFACEMETHODIMP WindPulseMediaSourceActivate::DetachObject() {
    std::lock_guard<std::mutex> lock(m_mutex);
    m_source.Reset();
    return S_OK;
}

// Forward IMFAttributes to internal store
IFACEMETHODIMP WindPulseMediaSourceActivate::GetItem(REFGUID guidKey, PROPVARIANT* pValue) { return m_attrs->GetItem(guidKey, pValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetItemType(REFGUID guidKey, MF_ATTRIBUTE_TYPE* pType) { return m_attrs->GetItemType(guidKey, pType); }
IFACEMETHODIMP WindPulseMediaSourceActivate::CompareItem(REFGUID guidKey, REFPROPVARIANT Value, BOOL* pbResult) { return m_attrs->CompareItem(guidKey, Value, pbResult); }
IFACEMETHODIMP WindPulseMediaSourceActivate::Compare(IMFAttributes* pTheirs, MF_ATTRIBUTES_MATCH_TYPE MatchType, BOOL* pbResult) { return m_attrs->Compare(pTheirs, MatchType, pbResult); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetUINT32(REFGUID guidKey, UINT32* punValue) { return m_attrs->GetUINT32(guidKey, punValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetUINT64(REFGUID guidKey, UINT64* punValue) { return m_attrs->GetUINT64(guidKey, punValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetDouble(REFGUID guidKey, double* pfValue) { return m_attrs->GetDouble(guidKey, pfValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetGUID(REFGUID guidKey, GUID* pguidValue) { return m_attrs->GetGUID(guidKey, pguidValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetStringLength(REFGUID guidKey, UINT32* pcchLength) { return m_attrs->GetStringLength(guidKey, pcchLength); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetString(REFGUID guidKey, LPWSTR pwszValue, UINT32 cchBufSize, UINT32* pcchLength) { return m_attrs->GetString(guidKey, pwszValue, cchBufSize, pcchLength); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetAllocatedString(REFGUID guidKey, LPWSTR* ppwszValue, UINT32* pcchLength) { return m_attrs->GetAllocatedString(guidKey, ppwszValue, pcchLength); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetBlobSize(REFGUID guidKey, UINT32* pcbBlobSize) { return m_attrs->GetBlobSize(guidKey, pcbBlobSize); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetBlob(REFGUID guidKey, UINT8* pBuf, UINT32 cbBufSize, UINT32* pcbBlobSize) { return m_attrs->GetBlob(guidKey, pBuf, cbBufSize, pcbBlobSize); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetAllocatedBlob(REFGUID guidKey, UINT8** ppBuf, UINT32* pcbSize) { return m_attrs->GetAllocatedBlob(guidKey, ppBuf, pcbSize); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetUnknown(REFGUID guidKey, REFIID riid, LPVOID* ppv) { return m_attrs->GetUnknown(guidKey, riid, ppv); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetItem(REFGUID guidKey, REFPROPVARIANT Value) { return m_attrs->SetItem(guidKey, Value); }
IFACEMETHODIMP WindPulseMediaSourceActivate::DeleteItem(REFGUID guidKey) { return m_attrs->DeleteItem(guidKey); }
IFACEMETHODIMP WindPulseMediaSourceActivate::DeleteAllItems() { return m_attrs->DeleteAllItems(); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetUINT32(REFGUID guidKey, UINT32 unValue) { return m_attrs->SetUINT32(guidKey, unValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetUINT64(REFGUID guidKey, UINT64 unValue) { return m_attrs->SetUINT64(guidKey, unValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetDouble(REFGUID guidKey, double fValue) { return m_attrs->SetDouble(guidKey, fValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetGUID(REFGUID guidKey, REFGUID guidValue) { return m_attrs->SetGUID(guidKey, guidValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetString(REFGUID guidKey, LPCWSTR wszValue) { return m_attrs->SetString(guidKey, wszValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetBlob(REFGUID guidKey, const UINT8* pBuf, UINT32 cbBufSize) { return m_attrs->SetBlob(guidKey, pBuf, cbBufSize); }
IFACEMETHODIMP WindPulseMediaSourceActivate::SetUnknown(REFGUID guidKey, IUnknown* pUnknown) { return m_attrs->SetUnknown(guidKey, pUnknown); }
IFACEMETHODIMP WindPulseMediaSourceActivate::LockStore() { return m_attrs->LockStore(); }
IFACEMETHODIMP WindPulseMediaSourceActivate::UnlockStore() { return m_attrs->UnlockStore(); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetCount(UINT32* pcItems) { return m_attrs->GetCount(pcItems); }
IFACEMETHODIMP WindPulseMediaSourceActivate::GetItemByIndex(UINT32 unIndex, GUID* pguidKey, PROPVARIANT* pValue) { return m_attrs->GetItemByIndex(unIndex, pguidKey, pValue); }
IFACEMETHODIMP WindPulseMediaSourceActivate::CopyAllItems(IMFAttributes* pDest) { return m_attrs->CopyAllItems(pDest); }
