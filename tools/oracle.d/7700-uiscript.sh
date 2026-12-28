# textentry, printmedia: UiScriptProbe's run over a script file: windows the game's own Lua makes over the main menu,
# then frames with the mouse and the keyboard, and every TextureDraw of the marked frames. textentry: UITextBox2 typed
# in (keys, mouse, cursor, selection, clipboard, blink). printmedia: the AtomUI window of a flier and of a newspaper.
for uiscript in textentry printmedia; do
  if sel $uiscript && gl_agent $uiscript; then jvm_agent="$HERE_J/target/original-probe/glchecks.jar"; game_case $uiscript UiScriptProbe "$HERE_J/tests/${uiscript}_script.txt" shared client; jvm_agent=; jvm_extra=; fi
done
