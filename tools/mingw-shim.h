/* Definitions that older mingw-w64 headers lack and whisper.cpp's ggml uses when built for
 * Windows from Linux. Pass with -include in CFLAGS/CXXFLAGS for x86_64-pc-windows-gnu. */
#ifdef _WIN32
#ifndef THREAD_POWER_THROTTLING_CURRENT_VERSION
typedef struct _THREAD_POWER_THROTTLING_STATE {
    unsigned long Version;
    unsigned long ControlMask;
    unsigned long StateMask;
} THREAD_POWER_THROTTLING_STATE;
#define THREAD_POWER_THROTTLING_CURRENT_VERSION 1
#define THREAD_POWER_THROTTLING_EXECUTION_SPEED 0x1
#endif
#endif
