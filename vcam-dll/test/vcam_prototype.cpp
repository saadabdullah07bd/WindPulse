#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <mfvirtualcamera.h>
#include <wrl/client.h>

#include <cstdio>
#include <cstring>
#include <string>

#include "../src/MediaSource.h"
#include "../src/guid.h"

namespace {

bool TestInProcessMediaSource() {
    std::printf("[Stage1-Test] Initializing WindPulseMediaSource in-process...\n");

    Microsoft::WRL::ComPtr<WindPulseMediaSource> source;
    source.Attach(new WindPulseMediaSource());
    HRESULT hr = source->Initialize();
    if (FAILED(hr)) {
        std::printf("FAIL: MediaSource::Initialize hr=0x%08lX\n", hr);
        return false;
    }

    Microsoft::WRL::ComPtr<IMFSourceReader> reader;
    hr = MFCreateSourceReaderFromMediaSource(source.Get(), nullptr, &reader);
    if (FAILED(hr)) {
        std::printf("FAIL: MFCreateSourceReaderFromMediaSource hr=0x%08lX\n", hr);
        return false;
    }

    Microsoft::WRL::ComPtr<IMFMediaType> mediaType;
    hr = reader->GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM, &mediaType);
    if (FAILED(hr)) {
        std::printf("FAIL: GetCurrentMediaType hr=0x%08lX\n", hr);
        return false;
    }

    UINT32 w = 0, h = 0;
    MFGetAttributeSize(mediaType.Get(), MF_MT_FRAME_SIZE, &w, &h);
    std::printf("[Stage1-Test] Negotiated format: %ux%u NV12\n", w, h);

    LONGLONG prevPts = -1;
    for (int i = 0; i < 10; ++i) {
        DWORD streamIdx = 0, flags = 0;
        LONGLONG pts = 0;
        Microsoft::WRL::ComPtr<IMFSample> sample;
        hr = reader->ReadSample(MF_SOURCE_READER_FIRST_VIDEO_STREAM, 0, &streamIdx, &flags, &pts, &sample);
        if (FAILED(hr) || !sample) {
            std::printf("FAIL: ReadSample[%d] hr=0x%08lX flags=0x%lX\n", i, hr, flags);
            return false;
        }
        DWORD totalLen = 0;
        sample->GetTotalLength(&totalLen);
        const DWORD expected = w * h * 3u / 2u;
        if (totalLen != expected || pts <= prevPts) {
            std::printf("FAIL: Frame[%d] len=%lu (expected %lu) pts=%lld prev=%lld\n", i, totalLen, expected, pts, prevPts);
            return false;
        }
        prevPts = pts;
        BYTE* pData = nullptr;
        DWORD curLen = 0;
        Microsoft::WRL::ComPtr<IMFMediaBuffer> buf;
        sample->ConvertToContiguousBuffer(&buf);
        if (buf && SUCCEEDED(buf->Lock(&pData, nullptr, &curLen)) && curLen > 0) {
            std::printf("[Stage1-Test] Frame %d OK: %lu bytes, pts=%lld, Y[0]=%u\n", i, totalLen, pts, pData[0]);
            buf->Unlock();
        } else {
            std::printf("[Stage1-Test] Frame %d OK: %lu bytes, pts=%lld (100ns)\n", i, totalLen, pts);
        }
    }

    reader.Reset();
    source->Shutdown();
    std::printf("[Stage1-Test] PASS: In-process NV12 source delivered 10 valid paced frames.\n");
    return true;
}

int RunLiveVirtualCameraPrototype() {
    BOOL supported = FALSE;
    HRESULT hr = MFIsVirtualCameraTypeSupported(MFVirtualCameraType_SoftwareCameraSource, &supported);
    if (FAILED(hr) || !supported) {
        std::printf("ERROR: Virtual camera type not supported on this OS (hr=0x%08lX, supported=%d)\n", hr, supported);
        return 2;
    }

    Microsoft::WRL::ComPtr<IMFVirtualCamera> vcam;
    hr = MFCreateVirtualCamera(
        MFVirtualCameraType_SoftwareCameraSource,
        MFVirtualCameraLifetime_Session,
        MFVirtualCameraAccess_CurrentUser,
        WINDSPULSE_FRIENDLY_NAME,
        WINDSPULSE_CLSID_STR,
        nullptr,
        0,
        &vcam
    );
    if (FAILED(hr)) {
        std::printf("ERROR: MFCreateVirtualCamera failed hr=0x%08lX (ensure windpulse_vcam.dll is registered via elevated regsvr32)\n", hr);
        return 3;
    }

    hr = vcam->Start(nullptr);
    if (FAILED(hr)) {
        std::printf("ERROR: IMFVirtualCamera::Start failed hr=0x%08lX\n", hr);
        return 4;
    }

    std::printf("LIVE: '%ls' is now registered and active (test pattern mode).\n", WINDSPULSE_FRIENDLY_NAME);
    std::printf("Open Windows Camera / OBS / Zoom to inspect. Press ENTER to stop and remove...\n");
    std::getchar();

    vcam->Stop();
    vcam->Remove();
    vcam->Shutdown();
    std::printf("Stopped and removed virtual camera.\n");
    return 0;
}

} // namespace

int main(int argc, char** argv) {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    if (FAILED(hr)) return 1;
    hr = MFStartup(MF_VERSION);
    if (FAILED(hr)) {
        CoUninitialize();
        return 1;
    }

    int rc = 0;
    if (argc > 1 && std::strcmp(argv[1], "--live") == 0) {
        rc = RunLiveVirtualCameraPrototype();
    } else {
        rc = TestInProcessMediaSource() ? 0 : 1;
    }

    MFShutdown();
    CoUninitialize();
    return rc;
}
