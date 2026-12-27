#pragma once

#include <guiddef.h>

// {8F4B9E2A-7C31-4D88-9A1E-5B2C7F4D1024}
static const GUID CLSID_WindPulseVirtualCam = {
    0x8f4b9e2a, 0x7c31, 0x4d88, { 0x9a, 0x1e, 0x5b, 0x2c, 0x7f, 0x4d, 0x10, 0x24 }
};

static constexpr wchar_t WINDSPULSE_CLSID_STR[] = L"{8F4B9E2A-7C31-4D88-9A1E-5B2C7F4D1024}";
static constexpr wchar_t WINDSPULSE_FRIENDLY_NAME[] = L"WindPulse Virtual Camera";
static constexpr wchar_t WINDSPULSE_VCAM_PIPE[] = L"\\\\.\\pipe\\WindPulseVCam";

// Windows 10 DirectShow Source Filter CLSID: {8F4B9E2B-7C31-4D88-9A1E-5B2C7F4D1025}
static const GUID CLSID_WindPulseDirectShowCam = {
    0x8f4b9e2b, 0x7c31, 0x4d88, { 0x9a, 0x1e, 0x5b, 0x2c, 0x7f, 0x4d, 0x10, 0x25 }
};
static constexpr wchar_t WINDSPULSE_DS_CLSID_STR[] = L"{8F4B9E2B-7C31-4D88-9A1E-5B2C7F4D1025}";
