# Lets whisper.cpp build for Windows with MinGW from Linux. Cargo passes this to CMake as
# CMAKE_PROJECT_INCLUDE (see .cargo/config.toml), so it runs after each project() call;
# it does nothing anywhere else.
if(MINGW)
    if(PROJECT_NAME STREQUAL "whisper.cpp")
        # Older MinGW headers lack a struct ggml uses to keep its threads off efficiency cores.
        add_compile_options(-include "${CMAKE_CURRENT_LIST_DIR}/mingw-shim.h")
        # GCC on Windows keeps the stack 16-byte aligned yet may spill AVX registers with
        # aligned 32-byte moves; the assembler writes every such move unaligned instead.
        add_compile_options("-Wa,-muse-unaligned-vector-move")
    elseif(PROJECT_NAME STREQUAL "ggml")
        # Cross-compiled, ggml leaves out the vector instructions of every PC since 2013
        # and runs several times slower. Psst checks the CPU has them before using it.
        foreach(option GGML_SSE42 GGML_AVX GGML_AVX2 GGML_BMI2 GGML_FMA GGML_F16C)
            set(${option} ON)
        endforeach()
        # ggml drops the "lib" from its archives on Windows, where rustc, linking with MinGW,
        # looks for libggml.a. Put it back once the targets exist.
        cmake_language(DEFER CALL set_target_properties ggml ggml-base ggml-cpu
            PROPERTIES PREFIX "lib")
    endif()
endif()
