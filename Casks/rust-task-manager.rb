cask "rust-task-manager" do
  version "0.1.0"
  sha256 "f67c9a9aa01914459b69ca1fc3dde7e0597fe4cfcd63dbfa65ed0f2790e94d83"

  url "https://github.com/SpaceCorps/rust-task-manager/releases/download/v#{version}/RustTaskManager-macos.dmg"
  name "Rust Task Manager"
  desc "Task manager with history, ports and a process tree"
  homepage "https://github.com/SpaceCorps/rust-task-manager"

  app "RustTaskManager.app"
  binary "#{appdir}/RustTaskManager.app/Contents/MacOS/rtm"

  zap trash: "~/Library/Application Support/RustTaskManager"
end
