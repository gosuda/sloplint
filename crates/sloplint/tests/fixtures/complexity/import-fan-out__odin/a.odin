package probe

import "vendor:glfw"
import "vendor:sdl2"
import "vendor:raylib"
import "vendor:stb"
import "vendor:miniaudio"
import "vendor:vulkan"
import "vendor:x11"
import "vendor:darwin"
import "vendor:windows"
import "vendor:linux"
import "vendor:webgl"
import "vendor:glad"
import "vendor:lua"
import "vendor:zlib"
import "vendor:cgltf"
import "vendor:ed25519"
import "vendor:hashmap"

init_all :: proc() {
    glfw.init()
    sdl.init()
}
