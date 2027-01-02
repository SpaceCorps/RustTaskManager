cask "rust-task-manager" do
  version "0.1.4"
  sha256 "09cd5df8afce280c52f5c8fd28ba82e9d24dc0fcd87d7aafbbd717babb6d8685"

  url "https://github.com/SpaceCorps/rust-task-manager/releases/download/v#{version}/RustTaskManager-macos.dmg"
  name "Rust Task Manager"
  desc "Task manager with history, ports and a process tree"
  homepage "https://github.com/SpaceCorps/rust-task-manager"

  app "RustTaskManager.app"
  binary "#{appdir}/RustTaskManager.app/Contents/MacOS/rtm"

  zap trash: "~/Library/Application Support/RustTaskManager"
end
