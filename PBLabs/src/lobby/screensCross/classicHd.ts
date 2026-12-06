const CLASSIC_HD_CSS = `
/* Classic UI HD Remaster — Point Blank Classic Gunmetal-Navy Vector Chrome (replaces stretched 2008 bitmap boxes) */
#pbcross,
#pbcross .pbui-stage,
#pbcross .pbui-design {
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  text-rendering: optimizeLegibility;
}

#pbcross .op-text {
  -webkit-font-smoothing: antialiased;
  text-rendering: optimizeLegibility;
  font-variant-numeric: tabular-nums;
}

#pbcross .cx-hd-canvas {
  display: block;
  width: 100%;
  height: 100%;
  pointer-events: none;
}

/* Strip blurry stretched 2008 9-slice bitmap chrome from windows, frames, backgrounds, and row/column boxes */
#pbcross [data-tpl="Window"] > .i3-spr,
#pbcross [data-tpl="InfoWin"] > .i3-spr,
#pbcross [data-tpl="Frame"] > .i3-spr,
#pbcross [data-tpl="DefaultBg"] > .i3-spr,
#pbcross [data-tpl="OptionBg"] > .i3-spr,
#pbcross [data-tpl="ColumnHead"] > .i3-spr,
#pbcross [data-tpl="RedTeamBg"] > .i3-spr,
#pbcross [data-tpl="BlueTeamBg"] > .i3-spr,
#pbcross [data-tpl="HorizonSeparate"] > .i3-spr,
#pbcross [data-tpl="VerticalSeparate"] > .i3-spr,
#pbcross [data-tpl="WindowSeparate"] > .i3-spr,
#pbcross [data-tpl="MenuBar"] > .i3-spr,
#pbcross [data-tpl="InfoBar"] > .i3-spr,
#pbcross [data-tpl="AnnounceBar"] > .i3-spr,
#pbcross [data-tpl="Context"] > .i3-spr,
#pbcross [data-tpl="Edit"] > .i3-spr,
#pbcross [data-tpl="Dropdown"] > .i3-spr,
#pbcross [data-tpl="DropdownWithScroll"] > .i3-spr:nth-child(-n+9),
#pbcross [data-tpl="PopupListWithScroll"] > .i3-spr {
  display: none !important;
}

/* Sleek Point Blank Classic HD gunmetal-navy windows with subtle header band (no glowing halo, no pasted ::after) */
#pbcross [data-tpl="Window"],
#pbcross [data-tpl="InfoWin"] {
  background:
    linear-gradient(180deg, rgba(34, 51, 74, 0.96) 0px, rgba(22, 33, 50, 0.96) 32px, rgba(13, 18, 28, 0.93) 33px, rgba(10, 14, 22, 0.95) 100%);
  border: 1px solid rgba(132, 166, 206, 0.34);
  border-radius: 4px;
  box-shadow:
    inset 0 1px 0 rgba(215, 232, 250, 0.16),
    inset 0 33px 0 -1px rgba(132, 166, 206, 0.08),
    0 16px 38px rgba(0, 0, 0, 0.72);
  box-sizing: border-box;
}

/* Hide ghost background box on outer popup wrappers (e.g. Community cmUserDetailInfoPopup) */
#pbcross [data-name="cmUserDetailInfoPopup"] {
  background: none !important;
  border: none !important;
  box-shadow: none !important;
}

#pbcross [data-tpl="Context"],
#pbcross [data-tpl="Dropdown"],
#pbcross [data-tpl="DropdownWithScroll"],
#pbcross [data-tpl="PopupListWithScroll"] {
  background: rgba(11, 16, 25, 0.97);
  border: 1px solid rgba(132, 166, 206, 0.36);
  border-radius: 3px;
  box-shadow: 0 10px 26px rgba(0, 0, 0, 0.75);
  box-sizing: border-box;
}

#pbcross [data-name="rrCreateMapPopup"],
#pbcross [data-name="rrMapPopup"],
#pbcross [data-name="rrTrainingDifficultyPopup"] {
  z-index: 30;
  pointer-events: auto;
  touch-action: none;
}

/* Inner recessed frames & list containers */
#pbcross [data-tpl="Frame"] {
  background: rgba(7, 11, 18, 0.56);
  border: 1px solid rgba(132, 166, 206, 0.16);
  border-radius: 3px;
  box-sizing: border-box;
}

#pbcross [data-tpl="DefaultBg"],
#pbcross [data-tpl="OptionBg"] {
  background: rgba(6, 10, 16, 0.58);
  border-radius: 2px;
}

/* Keep scrollbars & room-list highlight clean without double frame borders */
#pbcross [data-name="lbScrollFrame"],
#pbcross [data-name="lbUserListScrollFrame"],
#pbcross [data-name="rrScrollFrame"],
#pbcross [data-name="ssServerListScrollFrame"],
#pbcross [data-name="lbHeadFrame"],
#pbcross [data-name="lbListFrame"],
#pbcross [data-name^="ssSlot"] {
  background: transparent;
  border-color: transparent;
}

#pbcross [data-tpl="ColumnHead"] {
  background: linear-gradient(180deg, rgba(31, 46, 68, 0.92) 0%, rgba(19, 29, 44, 0.94) 100%);
  border-bottom: 1px solid rgba(132, 166, 206, 0.28);
}

#pbcross [data-tpl="WindowSeparate"] {
  background: linear-gradient(90deg, rgba(132, 166, 206, 0.04) 0%, rgba(132, 166, 206, 0.24) 50%, rgba(132, 166, 206, 0.04) 100%);
}

/* Red / Blue team panels in Ready Room */
#pbcross [data-tpl="RedTeamBg"] {
  background: linear-gradient(180deg, rgba(96, 26, 33, 0.42) 0%, rgba(30, 12, 16, 0.72) 100%);
  border: 1px solid rgba(220, 92, 102, 0.34);
  border-radius: 3px;
  box-shadow: inset 0 1px 0 rgba(255, 160, 168, 0.12);
  box-sizing: border-box;
}

#pbcross [data-tpl="BlueTeamBg"] {
  background: linear-gradient(180deg, rgba(24, 58, 108, 0.42) 0%, rgba(10, 20, 36, 0.72) 100%);
  border: 1px solid rgba(96, 165, 250, 0.34);
  border-radius: 3px;
  box-shadow: inset 0 1px 0 rgba(160, 210, 255, 0.12);
  box-sizing: border-box;
}

/* Clean row styling without broken horizontal/vertical bitmap outlines */
#pbcross [data-name^="lbColumn"],
#pbcross [data-name^="lbUserListSlot"],
#pbcross [data-name^="ssColumn"] {
  border-bottom: 1px solid rgba(148, 184, 224, 0.1);
  transition: background-color 90ms ease;
}

#pbcross [data-name^="rrRedOpen"],
#pbcross [data-name^="rrBlueOpen"] {
  background: rgba(255, 255, 255, 0.08);
}

/* Selection & hover highlight bars inside lists */
#pbcross [data-name="lbSelect"],
#pbcross [data-name="ssSelect"],
#pbcross [data-name="lbUserListSlotSelect"] {
  background: linear-gradient(90deg, rgba(56, 139, 253, 0.28) 0%, rgba(56, 139, 253, 0.12) 100%);
  box-shadow: inset 2px 0 0 #60a5fa;
}
#pbcross [data-name="lbFocus"],
#pbcross [data-name="ssFocus"],
#pbcross [data-name="lbUserListSlotFocus"] {
  background: rgba(148, 188, 232, 0.12);
}
#pbcross [data-name="rrRedSelect"] {
  background: linear-gradient(90deg, rgba(239, 68, 68, 0.28) 0%, rgba(239, 68, 68, 0.08) 100%);
  box-shadow: inset 2px 0 0 #f87171;
}
#pbcross [data-name="rrBlueSelect"] {
  background: linear-gradient(90deg, rgba(59, 130, 246, 0.28) 0%, rgba(59, 130, 246, 0.08) 100%);
  box-shadow: inset 2px 0 0 #60a5fa;
}
#pbcross [data-name="rrRedFocus"],
#pbcross [data-name="rrBlueFocus"] {
  background: rgba(255, 255, 255, 0.07);
}
#pbcross [data-name="lbSelect"] > .i3-spr,
#pbcross [data-name="lbFocus"] > .i3-spr,
#pbcross [data-name="ssSelect"] > .i3-spr,
#pbcross [data-name="ssFocus"] > .i3-spr,
#pbcross [data-name="rrRedSelect"] > .i3-spr,
#pbcross [data-name="rrRedFocus"] > .i3-spr,
#pbcross [data-name="rrBlueSelect"] > .i3-spr,
#pbcross [data-name="rrBlueFocus"] > .i3-spr,
#pbcross [data-name="lbUserListSlotSelect"] > .i3-spr,
#pbcross [data-name="lbUserListSlotFocus"] > .i3-spr {
  display: none !important;
}

/* Top announce strip & sleek Classic bottom MenuBar */
#pbcross [data-name="mbAnnounceBar"] {
  background: linear-gradient(180deg, rgba(8, 12, 20, 0.94) 0%, rgba(8, 12, 20, 0.82) 100%);
  border-bottom: 1px solid rgba(132, 166, 206, 0.2);
}

#pbcross [data-name="mbAnnounceBarCover"] {
  background: transparent !important;
  border: none !important;
  pointer-events: none;
}

/* Classic bottom MenuBar: brushed steel chassis + textured two-zone InfoBar (tactical carbon namecard left, brushed platinum EXP/Gold/Cash plate right) */
#pbcross [data-name="mbMenuBarBody"] {
  background:
    repeating-linear-gradient(90deg, rgba(255, 255, 255, 0.025) 0px, rgba(255, 255, 255, 0.025) 1px, transparent 1px, transparent 3px),
    linear-gradient(180deg, #626e80 0%, #444f5e 24%, #2a3240 72%, #1d232e 100%);
  border-top: 1px solid rgba(226, 232, 240, 0.56);
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.32), inset 0 -1px 0 rgba(0, 0, 0, 0.45), 0 -6px 22px rgba(0, 0, 0, 0.68);
}

#pbcross [data-name="mbInfoBar"] {
  background:
    repeating-linear-gradient(90deg, rgba(255, 255, 255, 0.03) 0px, rgba(255, 255, 255, 0.03) 1px, transparent 1px, transparent 4px),
    linear-gradient(90deg, #0d1420 0px, #131c2b 215px, #cdd7e3 216px, #b4c0cf 398px, #c4cedb 400px, #a9b5c4 574px);
  border: 1px solid rgba(15, 23, 42, 0.72);
  border-top-color: rgba(255, 255, 255, 0.42);
  border-radius: 3px;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.32), inset 2px 0 0 rgba(56, 189, 248, 0.42), 0 2px 6px rgba(0, 0, 0, 0.52);
  box-sizing: border-box;
  overflow: hidden;
}

#pbcross [data-name="mbInfoBar"]::before {
  content: "";
  position: absolute;
  left: 3px;
  top: 4px;
  width: 209px;
  bottom: 4px;
  border-radius: 2px;
  background:
    linear-gradient(135deg, rgba(56, 189, 248, 0.08) 0%, transparent 55%),
    repeating-linear-gradient(-45deg, rgba(255, 255, 255, 0.025) 0px, rgba(255, 255, 255, 0.025) 2px, transparent 2px, transparent 6px);
  border: 1px solid rgba(148, 184, 224, 0.22);
  pointer-events: none;
}

#pbcross [data-name="mbInfoBar"]::after {
  content: "";
  position: absolute;
  left: 216px;
  right: 0;
  top: 0;
  bottom: 0;
  background:
    repeating-linear-gradient(0deg, rgba(255, 255, 255, 0.08) 0px, rgba(255, 255, 255, 0.08) 1px, transparent 1px, transparent 3px),
    linear-gradient(180deg, rgba(255, 255, 255, 0.42) 0%, rgba(255, 255, 255, 0.06) 46%, rgba(15, 23, 42, 0.16) 100%);
  pointer-events: none;
}

#pbcross [data-name="mbSeparate1"],
#pbcross [data-name="mbSeparate2"] {
  width: 1px !important;
  background: rgba(15, 23, 42, 0.42);
  box-shadow: 1px 0 0 rgba(255, 255, 255, 0.38);
  z-index: 2;
}
#pbcross [data-name="mbSeparate1"] > .i3-spr,
#pbcross [data-name="mbSeparate2"] > .i3-spr {
  display: none !important;
}

#pbcross [data-name="mbNickname"] > .op-text {
  color: #f8fafc;
  font-weight: 700 !important;
  text-shadow: 0 1px 3px rgba(0, 0, 0, 0.92);
}
#pbcross [data-name="mbExp"] > .op-text,
#pbcross [data-name="mbExpText"] > .op-text,
#pbcross [data-name="mbPinoKey"] > .op-text,
#pbcross [data-name="mbPinoValue"] > .op-text,
#pbcross [data-name="mbNcCoinKey"] > .op-text,
#pbcross [data-name="mbNcCoinValue"] > .op-text {
  position: relative;
  z-index: 2;
  color: #0b1220 !important;
  font-weight: 800 !important;
  text-shadow: 0 1px 0 rgba(255, 255, 255, 0.42) !important;
}
#pbcross [data-name="mbPinoValue"] > .op-text,
#pbcross [data-name="mbNcCoinValue"] > .op-text {
  text-align: right;
  font-variant-numeric: tabular-nums;
}
#pbcross [data-name="mbExp"] {
  top: 7px !important;
  height: 15px !important;
}
#pbcross [data-name="mbExp"] > .op-text {
  font-size: 10.5px !important;
  letter-spacing: -0.1px;
}
#pbcross [data-name="mbExpBar"] {
  z-index: 3;
  left: 222px !important;
  top: 25px !important;
  width: 170px !important;
  height: 14px !important;
  background: transparent !important;
  border: none !important;
  box-sizing: border-box;
}
#pbcross [data-name="mbExpBar"] > .i3-spr,
#pbcross [data-name="mbExpGage"] {
  display: none !important;
}
#pbcross .cx-exp-track {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  gap: 5px;
}
#pbcross .cx-exp-badge {
  flex: 0 0 auto;
  font-family: "Inter", "Segoe UI", system-ui, sans-serif;
  font-size: 9px;
  font-weight: 900;
  letter-spacing: 0.4px;
  color: #0f172a;
  text-shadow: 0 1px 0 rgba(255, 255, 255, 0.45);
  line-height: 1;
}
#pbcross .cx-exp-rail {
  position: relative;
  flex: 1 1 auto;
  height: 12px;
  background: #0a1220;
  border: 1px solid rgba(15, 23, 42, 0.9);
  border-radius: 3px;
  box-shadow: inset 0 1px 3px rgba(0, 0, 0, 0.85), 0 1px 0 rgba(255, 255, 255, 0.42);
  overflow: hidden;
}
#pbcross .cx-exp-fill {
  height: 100%;
  width: 0%;
  background: linear-gradient(180deg, #7dd3fc 0%, #0284c7 55%, #0369a1 100%);
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.48), 0 0 8px rgba(56, 189, 248, 0.55);
  transition: width 200ms ease;
}
#pbcross .cx-exp-fill[data-max="1"] {
  background: linear-gradient(180deg, #67e8f9 0%, #0ea5e9 52%, #1d4ed8 100%);
}
#pbcross .cx-exp-pct {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  font-family: "Inter", "Segoe UI", system-ui, sans-serif;
  font-size: 8.5px;
  font-weight: 900;
  color: #f8fafc;
  text-shadow: 0 1px 2px rgba(0, 0, 0, 0.95);
  letter-spacing: 0.3px;
  pointer-events: none;
}

/* Brighten dim captions (#676d83 / #646464) & red warnings (#d20000) across Classic windows */
#pbcross [data-name="ssPrevCaption"] > .op-text,
#pbcross [data-name="ssRefreshCaption"] > .op-text,
#pbcross [data-name="ssEnterCaption"] > .op-text,
#pbcross [data-name="lbServerCaption"] > .op-text,
#pbcross [data-name="lbEnterCaption"] > .op-text,
#pbcross [data-name="lbRefreshCaption"] > .op-text,
#pbcross [data-name="lbCreateCaption"] > .op-text,
#pbcross [data-name$="Key"]:not([data-name="mbPinoKey"]):not([data-name="mbNcCoinKey"]) > .op-text {
  color: #cbd5e1 !important;
}
#pbcross [data-name^="shopWeaponSlotPurchase"] > .op-text {
  color: #f87171 !important;
}

/* Compact 3-channel layout (PC, Mobile, Cross-Play) with zero empty lined void */
#pbcross [data-name="ssServerWin"] {
  top: 174px !important;
  height: 320px !important;
}
#pbcross [data-name="ssListBg"] {
  top: 52px !important;
  height: 172px !important;
  background: rgba(7, 11, 18, 0.72) !important;
  border: 1px solid rgba(132, 166, 206, 0.22) !important;
  border-radius: 4px !important;
}
#pbcross [data-name="ssSelect"],
#pbcross [data-name="ssFocus"] {
  left: 4px !important;
  width: 367px !important;
  height: 50px !important;
  border-radius: 3px !important;
}
#pbcross [data-name="ssColumn1"] { top: 6px !important; height: 50px !important; }
#pbcross [data-name="ssColumn2"] { top: 60px !important; height: 50px !important; }
#pbcross [data-name="ssColumn3"] { top: 114px !important; height: 50px !important; }
#pbcross [data-name="ssColumn1"],
#pbcross [data-name="ssColumn2"],
#pbcross [data-name="ssColumn3"] {
  border-bottom: 1px solid rgba(148, 184, 224, 0.14) !important;
}
#pbcross [data-name="ssSlot1"],
#pbcross [data-name="ssSlot2"],
#pbcross [data-name="ssSlot3"] {
  height: 52px !important;
}
#pbcross [data-name^="ssSlotNumber"] {
  left: 4px !important;
  top: 2px !important;
  width: 44px !important;
  height: 46px !important;
}
#pbcross [data-name^="ssSlotNumber"] > .op-text {
  width: 44px !important;
  height: 46px !important;
  font-size: 15px !important;
  font-weight: 800 !important;
}
#pbcross [data-name^="ssSlotServer"] {
  left: 50px !important;
  top: 2px !important;
  width: 224px !important;
  height: 46px !important;
}
#pbcross [data-name^="ssSlotServer"] > .op-text {
  width: 224px !important;
  height: 46px !important;
  font-size: 11px !important;
  font-weight: 600 !important;
  line-height: 1.35 !important;
  white-space: pre-line !important;
  text-overflow: clip !important;
}
#pbcross [data-name^="ssSlotUserGage"] {
  left: 280px !important;
  top: 18px !important;
}
#pbcross [data-name="ssPrev"] {
  left: 112px !important;
  top: 242px !important;
}
#pbcross [data-name="ssRefresh"] {
  left: 194px !important;
  top: 242px !important;
}
#pbcross [data-name="ssEnter"] {
  left: 276px !important;
  top: 242px !important;
}

/* Replace stretched text-button bitmaps ONLY when .op-text label is present so no button ever renders blank */
#pbcross [data-tpl="ShotButton"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="Mission"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="ChangeTeam"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="Invitate"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="SearchHost"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="Ready"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="Start"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="CancelReady"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="CancelStart"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="Leave"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="OverTab"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="ClanInfoTab"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="ClanBattleTab"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="ClanSearchTab"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="ClanManagementTab"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="ContactTab"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="NoteTab"]:has(> .op-text) > .i3-spr,
#pbcross [data-tpl="LongButton"]:has(> .op-text) > .i3-spr,
#pbcross [data-name="lbQuickStart"]:has(> .op-text) > .i3-spr,
#pbcross [data-name="lbSpecialWar"]:has(> .op-text) > .i3-spr,
#pbcross [data-name="rrOption"]:has(> .op-text) > .i3-spr,
#pbcross [data-name^="ssServer_Tab"]:has(> .op-text) > .i3-spr {
  display: none !important;
}

#pbcross [data-tpl="ShotButton"]:has(> .op-text),
#pbcross [data-tpl="Mission"]:has(> .op-text),
#pbcross [data-tpl="ChangeTeam"]:has(> .op-text),
#pbcross [data-tpl="Invitate"]:has(> .op-text),
#pbcross [data-tpl="SearchHost"]:has(> .op-text),
#pbcross [data-tpl="Leave"]:has(> .op-text),
#pbcross [data-name="lbSpecialWar"],
#pbcross [data-name^="ssServer_Tab"] {
  background: linear-gradient(180deg, #324258 0%, #1d2736 100%);
  border: 1px solid rgba(154, 188, 226, 0.34);
  border-radius: 3px;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14), 0 2px 6px rgba(0, 0, 0, 0.45);
  box-sizing: border-box;
}

#pbcross [data-tpl="OverTab"]:has(> .op-text) {
  background: linear-gradient(180deg, rgba(28, 40, 58, 0.92) 0%, rgba(16, 23, 36, 0.96) 100%);
  border: 1px solid rgba(132, 166, 206, 0.28);
  border-bottom: none;
  border-radius: 3px 3px 0 0;
  box-sizing: border-box;
}
#pbcross [data-tpl="OverTab"]:has(> .op-text) > .op-text {
  color: #cbd5e1 !important;
  font-size: 11px !important;
  font-weight: 600 !important;
}

/* Crisp Shop & Inventory item slot cards */
#pbcross [data-tpl="Weapon"],
#pbcross [data-tpl="Character"] {
  background: linear-gradient(180deg, rgba(20, 30, 46, 0.85) 0%, rgba(11, 16, 26, 0.92) 100%);
  border: 1px solid rgba(132, 166, 206, 0.22);
  border-radius: 3px;
  box-sizing: border-box;
}
#pbcross [data-tpl="Weapon"] > .i3-spr,
#pbcross [data-tpl="Character"] > .i3-spr {
  opacity: 0.22;
}

/* Calm steel-blue accent for primary Classic actions */
#pbcross [data-tpl="Ready"],
#pbcross [data-tpl="Start"],
#pbcross [data-tpl="CancelReady"],
#pbcross [data-tpl="CancelStart"],
#pbcross [data-name="lbQuickStart"],
#pbcross [data-name="rrOption"],
#pbcross [data-name="lbCreateConfirm"],
#pbcross [data-name="lbJoinConfirm"],
#pbcross [data-name="rrAdvencedConfirm"],
#pbcross [data-name="cxMsgConfirm"] {
  background: linear-gradient(180deg, #2b6cb0 0%, #1a4576 100%);
  border: 1px solid rgba(125, 195, 255, 0.56);
  border-radius: 3px;
  box-shadow: inset 0 1px 0 rgba(220, 240, 255, 0.25), 0 3px 10px rgba(0, 0, 0, 0.5);
  box-sizing: border-box;
}

/* Crisp multi-line centered labels for remastered ReadyRoom, Lobby & Leave buttons */
#pbcross [data-tpl="Leave"] > .op-text,
#pbcross [data-name="lbQuickStart"] > .op-text,
#pbcross [data-name="lbSpecialWar"] > .op-text,
#pbcross [data-name="rrReady"] > .op-text,
#pbcross [data-name="rrCancelReady"] > .op-text,
#pbcross [data-name="rrStart"] > .op-text,
#pbcross [data-name="rrCancelStart"] > .op-text,
#pbcross [data-name="rrLeave"] > .op-text,
#pbcross [data-name="rrInvite"] > .op-text,
#pbcross [data-name="rrChange"] > .op-text {
  font-size: 11px !important;
  font-weight: 700 !important;
  color: #f1f5f9 !important;
  letter-spacing: 0.01em !important;
  white-space: normal !important;
  line-height: 1.15 !important;
  padding: 0 3px;
}

/* Eliminate chat input left hole left by hidden lbChatCombo / rrChatCombo */
#pbcross [data-name="lbChatBox"] {
  left: 28px !important;
  width: 540px !important;
  height: 22px !important;
}
#pbcross [data-name="rrChatBox"] {
  left: 21px !important;
  width: 595px !important;
  height: 22px !important;
}
#pbcross [data-name="clanMyClanChatBox"] {
  left: 0px !important;
  top: 254px !important;
  width: 450px !important;
  height: 24px !important;
}
#pbcross [data-name="lbChatBox"] > input,
#pbcross [data-name="rrChatBox"] > input,
#pbcross [data-name="clanMyClanChatBox"] > input {
  left: 8px !important;
  width: calc(100% - 16px) !important;
  height: 100% !important;
  font-size: 11.5px !important;
  color: #f8fafc !important;
}
#pbcross [data-name="lbChatBox"] > input::placeholder,
#pbcross [data-name="rrChatBox"] > input::placeholder,
#pbcross [data-name="clanMyClanChatBox"] > input::placeholder {
  color: rgba(148, 163, 184, 0.72);
}

/* Classic Clan & Community HD Tabs */
#pbcross [data-tpl="ClanInfoTab"]:has(> .op-text),
#pbcross [data-tpl="ClanBattleTab"]:has(> .op-text),
#pbcross [data-tpl="ClanSearchTab"]:has(> .op-text),
#pbcross [data-tpl="ClanManagementTab"]:has(> .op-text),
#pbcross [data-tpl="ContactTab"]:has(> .op-text),
#pbcross [data-tpl="NoteTab"]:has(> .op-text) {
  background: linear-gradient(180deg, rgba(35, 48, 68, 0.94) 0%, rgba(18, 26, 38, 0.97) 100%);
  border: 1px solid rgba(132, 166, 206, 0.28);
  border-bottom: none;
  border-radius: 3px 3px 0 0;
  box-sizing: border-box;
}
#pbcross [data-tpl="ClanInfoTab"][data-active="1"],
#pbcross [data-tpl="ClanBattleTab"][data-active="1"],
#pbcross [data-tpl="ClanSearchTab"][data-active="1"],
#pbcross [data-tpl="ClanManagementTab"][data-active="1"],
#pbcross [data-tpl="ContactTab"][data-active="1"],
#pbcross [data-tpl="NoteTab"][data-active="1"] {
  background: linear-gradient(180deg, #2563eb 0%, #1d4ed8 100%);
  border-color: rgba(147, 197, 253, 0.68);
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.28);
}
#pbcross [data-tpl="ClanInfoTab"] > .op-text,
#pbcross [data-tpl="ClanBattleTab"] > .op-text,
#pbcross [data-tpl="ClanSearchTab"] > .op-text,
#pbcross [data-tpl="ClanManagementTab"] > .op-text,
#pbcross [data-tpl="ContactTab"] > .op-text,
#pbcross [data-tpl="NoteTab"] > .op-text {
  color: #cbd5e1 !important;
  font-size: 11px !important;
  font-weight: 700 !important;
}
#pbcross [data-tpl="ClanInfoTab"][data-active="1"] > .op-text,
#pbcross [data-tpl="ClanBattleTab"][data-active="1"] > .op-text,
#pbcross [data-tpl="ClanSearchTab"][data-active="1"] > .op-text,
#pbcross [data-tpl="ClanManagementTab"][data-active="1"] > .op-text,
#pbcross [data-tpl="ContactTab"][data-active="1"] > .op-text,
#pbcross [data-tpl="NoteTab"][data-active="1"] > .op-text {
  color: #ffffff !important;
}
#pbcross [data-tpl="LongButton"]:has(> .op-text) {
  background: linear-gradient(180deg, #324258 0%, #1d2736 100%);
  border: 1px solid rgba(154, 188, 226, 0.34);
  border-radius: 3px;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14), 0 2px 6px rgba(0, 0, 0, 0.45);
  box-sizing: border-box;
}
#pbcross [data-tpl="LongButton"][data-active="1"] {
  background: linear-gradient(180deg, #2b6cb0 0%, #1a4576 100%);
  border-color: rgba(125, 195, 255, 0.62);
}
#pbcross [data-tpl="LongButton"] > .op-text {
  color: #f1f5f9 !important;
  font-size: 11px !important;
  font-weight: 700 !important;
}
#pbcross [data-name="clanMyClanExpFrame"] {
  background: rgba(5, 10, 18, 0.92);
  border: 1px solid rgba(132, 166, 206, 0.34);
  border-radius: 2px;
  overflow: hidden;
}
#pbcross [data-name="clanMyClanExpBar"] > .i3-spr {
  display: none !important;
}
#pbcross [data-name="clanMyClanExpBar"] {
  background: linear-gradient(180deg, #38bdf8 0%, #0284c7 60%, #0369a1 100%);
  box-shadow: inset 0 1px 0 rgba(224, 242, 254, 0.45), 0 0 8px rgba(34, 211, 238, 0.35);
  border-radius: 1px;
  transition: width 160ms ease;
}
#pbcross [data-name="clanBestListColumnHead"] > .op-text,
#pbcross [data-name="clanMemberListColumnHead"] > .op-text,
#pbcross [data-name="clanInfoHistoryListColumnHead"] > .op-text {
  color: #e2e8f0 !important;
  font-weight: 700 !important;
}
#pbcross [data-name^="clanBestListColumn"],
#pbcross [data-name^="clanMemberListColumn"],
#pbcross [data-name^="clanInfoHistoryListColumn"] {
  border-bottom: 1px solid rgba(148, 184, 224, 0.12);
}
#pbcross [data-name="clanBestListColumnHead"],
#pbcross [data-name="clanMemberListColumnHead"],
#pbcross [data-name="clanInfoHistoryListColumnHead"] {
  border-bottom: 1px solid rgba(148, 184, 224, 0.28);
}
#pbcross [data-name="clanMyClanAddressStatic"] {
  width: 130px !important;
}
#pbcross [data-name="clanMyClanAddressValue"] {
  left: 152px !important;
  top: -5px !important;
  width: 260px !important;
  height: 23px !important;
}
#pbcross [data-tpl="Null"]:has(> .op-text) > .i3-spr {
  display: none !important;
}
#pbcross [data-name="clanMyClanChatTextBox"] {
  position: relative;
  z-index: 3;
  pointer-events: auto;
  overflow-y: auto;
  padding: 6px 8px;
  box-sizing: border-box;
  font-family: "Inter", "Segoe UI", "Roboto", system-ui, sans-serif;
  font-size: 11.5px;
  line-height: 1.42;
}
#pbcross .cx-clan-chat-hint {
  color: #60a5fa;
  font-weight: 600;
  margin-bottom: 4px;
}
#pbcross .cx-clan-chat-line {
  color: #e2e8f0;
  word-break: break-word;
  margin-bottom: 2px;
}

/* Tactile hover & active polish on classic buttons */
#pbcross [data-cls="Button"] {
  transition: filter 110ms ease, box-shadow 110ms ease, transform 70ms ease;
  border-radius: 3px;
}
#pbcross [data-cls="Button"]:hover {
  filter: brightness(1.14);
  box-shadow: 0 0 0 1px rgba(147, 197, 253, 0.48), 0 4px 12px rgba(0, 0, 0, 0.45);
}
#pbcross [data-cls="Button"]:active {
  transform: translateY(0.5px);
  filter: brightness(0.96);
}
#pbcross [data-cls="Button"] > .op-text {
  text-shadow: 0 1px 2px rgba(0, 0, 0, 0.94);
}

/* Prevent narrow room-list Mode & Status columns from truncating ("Deathmatc", "On standb") */
#pbcross [data-name^="lbSlotMode"] {
  width: 62px !important;
  left: 31px !important;
}
#pbcross [data-name^="lbSlotMode"] > .op-text,
#pbcross [data-name^="lbSlotState"] > .op-text {
  width: 100% !important;
  font-size: 9.5px !important;
  letter-spacing: -0.25px !important;
  text-overflow: clip !important;
}

/* Clean crisp inputs & EditBoxes */
#pbcross [data-tpl="Edit"] {
  background: rgba(7, 11, 18, 0.85);
  border: 1px solid rgba(148, 184, 224, 0.28);
  border-radius: 2px;
  box-sizing: border-box;
}
#pbcross input,
#pbcross textarea {
  font-family: "Inter", "Segoe UI", "Roboto", "Noto Sans", system-ui, -apple-system, sans-serif;
  outline: none;
  transition: border-color 120ms ease, box-shadow 120ms ease;
}
#pbcross [data-tpl="Edit"]:focus-within {
  border-color: rgba(96, 165, 250, 0.78);
  box-shadow: 0 0 0 1px rgba(96, 165, 250, 0.32);
}

/* Keep PING/FPS + Server badge cleanly in the top header bar, never overlapping Lobby/ReadyRoom window captions */
#pbcross > div[style*="ui-monospace"] {
  top: 6px !important;
  right: 10px !important;
  height: 26px !important;
  padding: 0 10px !important;
  z-index: 54 !important;
  border-color: rgba(148, 188, 232, 0.32) !important;
  background: rgba(8, 12, 20, 0.94) !important;
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.55) !important;
}
`;

export function ensureClassicHdStyle(): void {
  if (typeof document === "undefined") return;
  const existing = document.getElementById("pb-classic-hd") as HTMLStyleElement | null;
  if (existing) {
    existing.disabled = false;
    return;
  }
  const st = document.createElement("style");
  st.id = "pb-classic-hd";
  st.textContent = CLASSIC_HD_CSS;
  document.head.appendChild(st);
}

export function setClassicHdEnabled(enabled: boolean): void {
  if (typeof document === "undefined") return;
  const st = document.getElementById("pb-classic-hd") as HTMLStyleElement | null;
  if (st) st.disabled = !enabled;
}
