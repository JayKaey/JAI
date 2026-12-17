# Run by CMake as it opens ggml inside whisper.cpp (`.cargo/config.toml` names this file).
# Some of its Vulkan shaders include rte.glsl twice and so declare one rounding mode twice. glslang
# dropped the repeat until 1.4.363; later ones keep it, glslc refuses the shader, and J.A.I. fails
# to link ("undefined symbol: set_rows_f32_i32_rte_data"). Included once, it is declared once.
# (whisper.cpp itself has dropped the file since; this goes when whisper-rs-sys is newer than 0.15.)
set(rte "${CMAKE_CURRENT_SOURCE_DIR}/src/ggml-vulkan/vulkan-shaders/rte.glsl")
file(READ "${rte}" text)
if(NOT text MATCHES "RTE_GLSL")
  file(WRITE "${rte}" "#ifndef RTE_GLSL\n#define RTE_GLSL\n${text}\n#endif\n")
endif()
