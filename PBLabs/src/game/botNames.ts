/** Bot names by slot: every peer derives the same name of an AI slot (the wire carries none). [RECRIADO] */
export const BOT_NAMES = [
  "RRQ_Vyn", "EVOS_Kage", "BTR_Zuxxy", "ONIC_Sanz", "NXL_Hades", "XCN_Razor", "AURA_Maut", "AE_Kuro",
  "DG_Blaze", "GEEK_Raze", "BOOM_Zero", "PRX_Fury", "T1_Nero", "IDN_Wick", "KINGS_Cobra", "ELITE_Apex",
  "GARUDA_Mamba", "DELTA_Rival", "VIPER_Ghost", "NOVA_Sniper", "RRQ_Valk", "EVOS_Bara", "BTR_Rush", "ONIC_Ryu",
  "NXL_Kael", "XCN_Tyson", "AURA_Alucard", "AE_Putar", "DG_Sys", "GEEK_Raka", "BOOM_Dimas", "PRX_Bayu",
  "T1_Rizky", "IDN_Fajar", "KINGS_Zaki", "ELITE_Aldi", "GARUDA_Rama", "DELTA_Gibran", "VIPER_Shadow", "NOVA_Reaper",
];

export const botNameOfSlot = (slot: number): string => BOT_NAMES[slot % BOT_NAMES.length];
