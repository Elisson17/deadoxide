#!/bin/sh
# Measures the site's "Menus, interface, settings" area (id `ui` in tools/gen_progress.mjs). The area is a fixed list
# of the original game's interface items below (its screens, panels, settings files and the UI plumbing under them),
# each with the oracle cases that prove it (original Java vs the Rust port, byte for byte: tools/oracle.sh) and the
# original code it stands for (L: a file or folder under media/lua, J: a class or package under ./decompiled).
# An item counts as proven only if it has checks and every one of them passes on this run; an item without any
# oracle case is unproven by definition. Two numbers come out, both written to docs/ui_measure.json (read by
# gen_progress.mjs):
#   items     proven items / all items
#   code      lines of original code of the proven items / lines of all items (the score: a big panel weighs more
#             than a small state)
# A proven item means its oracle cases are identical in the scenarios those cases run, not that every branch of its
# code is covered.
#   sh tools/measure_ui.sh                 every item
#   ITEMS="9 12" sh tools/measure_ui.sh    only those items (the others keep their previous result)
cd "$(dirname "$0")/.." || exit 2
export PATH="$HOME/.cargo/bin:$PATH"
mkdir -p target/oracle
LOG=target/oracle/measure_ui.log
: >"$LOG"
OUT=docs/ui_measure.json

# id|name|checks (oracle case names)|original code (L: media/lua path, J: decompiled path)
ITEM_LIST='1|logo screens (TISLogoState)|tislogo|J:zombie/gameStates/TISLogoState.java
2|game state machine and terms of service|gamestates|J:zombie/gameStates/GameStateMachine.java J:zombie/gameStates/TermsOfServiceState.java L:client/ISUI/ISTermsOfServiceUI.lua
3|main menu state: startup, update, render|msstate msmain msstartup msrender|J:zombie/gameStates/MainScreenState.java
4|main menu screen: the Lua UI built, drawn and clicked|luagame menudraw menuinput|L:client/OptionScreens/MainScreen.lua J:zombie/ui/UIManager.java J:zombie/ui/UIElement.java
5|main menu background video (Bink)|bink|J:zombie/core/textures/VideoTexture.java
6|save info read by Continue and the load screen (getSaveInfo, checkSavePlayerExists)|saveinfo|J:zombie/Lua/LuaManager.java#getSaveInfo#checkSavePlayerExists
7|Continue to the loading screen|loadingqueue gameloading|J:zombie/gameStates/LoadingQueueState.java J:zombie/gameStates/GameLoadingState.java J:zombie/ui/LoadingQueueUI.java
8|in-game state control flow|ingame|J:zombie/gameStates/IngameState.java
9|settings file options.ini (Core.loadOptions, saveOptions, ConfigFile and the option classes)|options|J:zombie/config J:zombie/core/Core.java#loadOptions#saveOptions#addFakeOptionsForWriting#upgradeOptionValue#handleNewSaveFolderFormat
10|options screen|menuscreens|L:client/OptionScreens/MainOptions.lua L:client/OptionScreens/GameOption.lua L:client/OptionScreens/ISGameSounds.lua
11|key bindings (keys.ini, rebinding)|menuscreens|L:shared/keyBinding.lua L:client/ISUI/ISSetKeybindDialog.lua L:client/ISUI/ISDuplicateKeybindDialog.lua
12|mod and map info (ChooseGameInfo) and mod loading|mods choosegameinfo|J:zombie/gameStates/ChooseGameInfo.java
13|new game: mode, world, map, sandbox options, spawn|-|L:client/OptionScreens/NewGameScreen.lua L:client/OptionScreens/WorldSelect.lua L:client/OptionScreens/MapSpawnSelect.lua L:client/OptionScreens/MapsOrder.lua L:client/OptionScreens/SandboxOptions.lua
14|character creation|-|L:client/OptionScreens/CharacterCreationMain.lua L:client/OptionScreens/CharacterCreationProfession.lua L:client/OptionScreens/CharacterCreationAvatar.lua
15|credits screen|menuscreens|L:client/OptionScreens/CreditsScreen.lua
16|multiplayer screens (server list, connect, coop)|-|L:client/OptionScreens/ConnectToServer.lua L:client/OptionScreens/ServerConnectPopup.lua L:client/OptionScreens/BootstrapConnectPopup.lua L:client/OptionScreens/CoopCharacterCreation.lua L:client/OptionScreens/CoopCharacterCreationMain.lua L:client/OptionScreens/CoopCharacterCreationProfession.lua L:client/OptionScreens/CoopMapSpawnSelect.lua L:client/OptionScreens/CoopOptionsScreen.lua L:client/OptionScreens/CoopUserName.lua L:client/OptionScreens/MultiplayerUI.lua L:client/OptionScreens/ServerSettingsScreen.lua L:client/OptionScreens/InviteFriends.lua L:client/OptionScreens/ISScoreboard.lua
17|fonts and text drawing|fonts|J:zombie/ui/TextManager.java J:zombie/core/fonts
18|translations|translator|J:zombie/core/Translator.java
19|XUI scripts (skins, styles, layouts) and UI texture packs|xui texturepacks|J:zombie/scripting/ui J:zombie/core/textures/TexturePackPage.java
20|in-game HUD (moodles, clock, equipped items, speed controls, action progress)|-|J:zombie/ui/MoodlesUI.java J:zombie/ui/Clock.java J:zombie/ui/SpeedControls.java J:zombie/ui/ActionProgressBar.java L:client/ISUI/ISEquippedItem.lua L:client/ISUI/SpeedControlsHandler.lua L:client/ISUI/ISProgressBar.lua
21|inventory and loot windows|-|L:client/ISUI/ISInventoryPage.lua L:client/ISUI/ISInventoryPane.lua L:client/ISUI/InventoryWindow L:client/ISUI/LootWindow
22|context menus (world, inventory, moveables)|-|L:client/ISUI/ISContextMenu.lua L:client/ISUI/ISWorldObjectContextMenu.lua L:client/ISUI/ISInventoryPaneContextMenu.lua L:client/ISUI/ISMoveableContextMenu.lua L:client/Context
23|health panel|-|L:client/XpSystem/ISUI/ISHealthPanel.lua L:client/ISUI/BodyParts J:zombie/ui/NewHealthPanel.java J:zombie/ui/UI_BodyPart.java
24|character info, skills and protection panels|-|L:client/XpSystem/ISUI/ISCharacterInfo.lua L:client/XpSystem/ISUI/ISCharacterInfoWindow.lua L:client/XpSystem/ISUI/ISCharacterScreen.lua L:client/XpSystem/ISUI/ISCharacterProtection.lua L:client/XpSystem/ISUI/ISClothingInsPanel.lua L:client/XpSystem/ISUI/ISSkillProgressBar.lua
25|crafting and building windows|-|L:client/ISUI/Crafting L:client/ISUI/ISCraftingUI.lua L:client/ISUI/Building L:client/Entity
26|world map and mini map|-|L:client/ISUI/Maps J:zombie/worldMap
27|tooltips|-|L:client/ISUI/ISToolTip.lua L:client/ISUI/ISToolTipInv.lua J:zombie/ui/ObjectTooltip.java
28|in-game menus: pause, death screen, sleep, dialogs|-|L:client/ISUI/ISPostDeathUI.lua L:client/ISUI/ISSleepDialog.lua L:client/ISUI/ISModalDialog.lua L:client/ISUI/ISModalRichText.lua J:zombie/ui/ModalDialog.java
29|radial menus and gamepad UI|-|L:client/ISUI/ISRadialMenu.lua L:client/ISUI/ISFirearmRadialMenu.lua L:client/ISUI/ISEmoteRadialMenu.lua L:client/ISUI/Gamepad L:client/JoyPad J:zombie/ui/RadialMenu.java
30|load game screen (the Lua list and its buttons)|menuload|L:client/OptionScreens/LoadGameScreen.lua
31|mods screen (ModSelector, mod info, nag panel)|menuscreens|L:client/OptionScreens/ModSelector L:client/OptionScreens/ModMoreInfo.lua L:client/OptionScreens/ISModsNagPanel.lua
32|XUI skin and builder on the Lua side|-|L:client/ISUI/ISXuiSkin.lua L:client/ISUI/ISXuiBuilder.lua L:client/ISUI/ISXuiTableLayout.lua'

want=" ${ITEMS:-$(echo "$ITEM_LIST" | cut -d'|' -f1 | tr '\n' ' ')} "
cargo build -q --release -p zomboid-engine || exit 1

RAN=target/oracle/measure_ui.ran
: >"$RAN"
result() { # result <case>: OK or FAIL (each case runs once per measurement; called in a subshell, so cached in $RAN)
  c=$1
  hit=$(grep "^$c=" "$RAN" | head -1 | cut -d= -f2)
  [ -n "$hit" ] && { echo "$hit"; return; }
  line=$(sh tools/oracle.sh "$c" 2>&1 | tee -a "$LOG" | grep -E "^(OK|FAIL) +$c\b" | tail -1)
  case "$line" in OK*) r=OK;; *) r=FAIL;; esac
  echo "$c $r" >>"$LOG"
  echo "$c=$r" >>"$RAN"
  echo $r
}

prev=$(cat "$OUT" 2>/dev/null)
item_json=""
echo "$ITEM_LIST" | {
  while IFS='|' read -r id name checks code; do
    lines=$(node tools/ui_code_lines.mjs $code)
    if [ "${want#* $id }" = "$want" ]; then
      old=$(printf '%s' "$prev" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{try{const j=JSON.parse(s);const f=j.items.find(f=>f.id==+process.argv[1]);if(f)process.stdout.write(JSON.stringify(f))}catch{}})' "$id")
      [ -n "$old" ] && { item_json="$item_json${item_json:+,}$old"; continue; }
    fi
    ok=true; detail=""
    if [ "$checks" = "-" ]; then ok=false; else
      for c in $checks; do
        r=$(result "$c")
        echo "item $id $c: $r"
        [ "$r" = OK ] || ok=false
        detail="$detail${detail:+,}{\"check\":\"$c\",\"result\":\"$r\"}"
      done
    fi
    codej=$(echo "$code" | sed 's/ /","/g')
    item_json="$item_json${item_json:+,}{\"id\":$id,\"name\":\"$name\",\"proven\":$ok,\"codeLines\":$lines,\"code\":[\"$codej\"],\"checks\":[$detail],\"date\":\"$(date -u +%Y-%m-%d)\"}"
  done
  cat >"$OUT" <<EOF
{
  "date": "$(date -u +%Y-%m-%d)",
  "platform": "$(case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) echo windows;; *) echo linux;; esac)",
  "commit": "$(git rev-parse --short HEAD)",
  "command": "sh tools/measure_ui.sh",
  "items": [$item_json]
}
EOF
}
node -e 'const j=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));const p=j.items.filter(f=>f.proven);const L=a=>a.reduce((s,f)=>s+f.codeLines,0);console.log("items proven:",p.length,"of",j.items.length,"; code:",L(p),"of",L(j.items),"lines =",(100*L(p)/L(j.items)).toFixed(1)+"%");for(const f of j.items)console.log(f.proven?"  OK  ":"  NO  ",f.id,f.name,f.codeLines,f.checks.length?f.checks.filter(c=>c.result!="OK").map(c=>c.check).join(" "):"(no oracle)")' "$OUT"
