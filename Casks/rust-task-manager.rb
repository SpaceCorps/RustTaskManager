cask "rust-task-manager" do
  version "0.1.3"
  sha256 "cb3480e64ebf8da17aaa4d1d031775eccca851fe1301a202443d2c3ebbc84366"

  url "https://github.com/SpaceCorps/rust-task-manager/releases/download/v#{version}/RustTaskManager-macos.dmg"
  name "Rust Task Manager"
  desc "Task manager with history, ports and a process tree"
  homepage "https://github.com/SpaceCorps/rust-task-manager"

  app "RustTaskManager.app"
  binary "#{appdir}/RustTaskManager.app/Contents/MacOS/rtm"

  zap trash: "~/Library/Application Support/RustTaskManager"
end
