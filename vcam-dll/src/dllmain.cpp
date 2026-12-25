#include <windows.h>
#include <shlwapi.h>
#include <wrl/client.h>

#include <atomic>
#include <new>
#include <string>

#include "MediaSourceActivate.h"
#include "guid.h"

namespace {

HMODULE g_hModule = nullptr;
std::atomic<long> g_serverLocks{ 0 };

class WindPulseClassFactory final : public IClassFactory {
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

        Microsoft::WRL::ComPtr<WindPulseMediaSourceActivate> activator;
        activator.Attach(new (std::nothrow) WindPulseMediaSourceActivate());
        if (!activator) return E_OUTOFMEMORY;

        HRESULT hr = activator->Initialize();
        if (FAILED(hr)) return hr;

        return activator->QueryInterface(riid, ppv);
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
    return (g_serverLocks.load(std::memory_order_acquire) == 0) ? S_OK : S_FALSE;
}

STDAPI DllGetClassObject(REFCLSID rclsid, REFIID riid, LPVOID* ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;
    if (rclsid != CLSID_WindPulseVirtualCam) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }

    Microsoft::WRL::ComPtr<WindPulseClassFactory> factory;
    factory.Attach(new (std::nothrow) WindPulseClassFactory());
    if (!factory) return E_OUTOFMEMORY;

    return factory->QueryInterface(riid, ppv);
}

STDAPI DllRegisterServer() {
    wchar_t modulePath[MAX_PATH]{};
    const DWORD len = GetModuleFileNameW(g_hModule, modulePath, MAX_PATH);
    if (len == 0 || len >= MAX_PATH) {
        return HRESULT_FROM_WIN32(GetLastError());
    }

    const std::wstring clsidKey = std::wstring(L"SOFTWARE\\Classes\\CLSID\\") + WINDSPULSE_CLSID_STR;
    const std::wstring inprocKey = clsidKey + L"\\InprocServer32";

    HRESULT hr = WriteRegString(HKEY_LOCAL_MACHINE, clsidKey.c_str(), nullptr, WINDSPULSE_FRIENDLY_NAME);
    if (FAILED(hr)) return hr;

    hr = WriteRegString(HKEY_LOCAL_MACHINE, inprocKey.c_str(), nullptr, modulePath);
    if (FAILED(hr)) return hr;

    hr = WriteRegString(HKEY_LOCAL_MACHINE, inprocKey.c_str(), L"ThreadingModel", L"Both");
    return hr;
}

STDAPI DllUnregisterServer() {
    const std::wstring clsidKey = std::wstring(L"SOFTWARE\\Classes\\CLSID\\") + WINDSPULSE_CLSID_STR;
    const LSTATUS st = SHDeleteKeyW(HKEY_LOCAL_MACHINE, clsidKey.c_str());
    if (st == ERROR_SUCCESS || st == ERROR_FILE_NOT_FOUND) {
        return S_OK;
    }
    return HRESULT_FROM_WIN32(st);
}
