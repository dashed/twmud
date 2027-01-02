# World Atlas, Zones, Sectors & Calendar

> **Wiki Navigation:** [Home](Home.md) · [Getting Started](Getting-Started.md) · [Web Client Manual](Web-Client-Manual.md) · [Command Reference](Command-Reference.md) · [Combat and Equipment](Combat-and-Equipment.md) · [Classes and Races](Classes-and-Races.md) · [Spells and Skills](Spells-and-Skills.md) · [Guilds and Clans](Guilds-and-Clans.md) · [Glossary](Glossary.md) · [Builder and Gods Manual](Builder-and-Gods-Manual.md)

Thieves' World MUD spans **150 zones**, **11,323 rooms**, **3,148 monster templates**, **2,965 item templates**, and **65 shops**, anchored around the frontier port city of **Sanctuary** in the **Ranken Empire** and expanding outward across multiple continents, oceans, underworlds, and outer planes.

You can query area recommendations and directions in-game at any time with `zonehelp`:
- `zonehelp` — lists all documented areas.
- `zonehelp L<level>` — lists areas suitable for your level (for example, `zonehelp L20`).
- `zonehelp <number|name>` — shows lore, level range, and directions from Sanctuary (for example, `zonehelp xanth`).

---

## World Geography & Major Regions

### Sanctuary: The Hub City
Sanctuary—the gritty southern port city of the Ranken Empire from Robert Asprin and Lynn Abbey's *Thieves' World* series—is where every adventurer's journey begins and converges. It spans several tightly linked zones:

| Zone Index (Label) | Name | Room VNUMs | Highlights |
| --- | --- | --- | --- |
| 16 (`#250`) | **Newbie Academy** | `1750–1883` | *Sanctuary Academy* above Market Square (levels 1–10); training halls, starter loot, and lower guildmasters (`#1824–#1830`). |
| 27 (`#440`) | **Sanctuary Proper** | `2998–3056` | **Portal of Creation** (`#3001`), **Fountain Square** (`#3005`), **Tower Inn & Reception** (`#3006–#3008`), **Old Market Square** (`#3014`), **Old Tower Square** (`#3025`), **The Old Morgue** (`#3031`), shops, stables, and lower Cleric/Mage/Warrior/Thief guilds. |
| 28 (`#460`) | **Sanctuary Zoo** | `3057–3086` | Just south of Tower Square (levels 1–20); connects in its southwest corner to the **Deadly Creatures Exhibit** (`#1390`, levels 15–25). |
| 29 (`#480`) | **Sanctuary South** | `3087–3147` | Penny Lane, **The Pier** (`#3142–#3144`, where ships sail to Sherranpip and pirates raid), and *Kubla's Castle* (`#3146`). |
| 30 (`#490`) | **Vulgar Unicorn** | `3148–3200` | The iconic **Vulgar Unicorn Tavern** (`#3150–#3157`, *One Thumb's Office*, secret stairway) and *Ambition Square / Alley*. |
| 34 (`#520`) | **Sanctuary Graveyard** | `3400–3410` | South of the West Gate and east (levels 5–20); watch out for the locking grate, and paths onward to the **Cemetary & Haunted Castle** (`#1820`). |
| 23 (`#360`) & 145 (`#3500`) | **Sanctuary New / New Sanctuary SE** | `2601–2645`, `33400–35999` | Expanded Sanctuary districts, quests, and southeastern neighborhoods. |
| 2 (`#60`) & 87 (`#1440`) | **Temple Annex & Temple Maze** | `50–180`, `10851–10955` | North inside the East Gate (levels 5–15); ancient temple sealed after Ryadel's horde, with the labyrinthine Temple Maze beneath. |
| 63 (`#1100`) & 75 (`#1290`) | **Sewers & Maze / Thieves Den** | `7000–7445`, `8875–9200` | Dank tunnels beneath Sanctuary (levels 10–50) and Arax's private *Thieves Den* (levels 5–15). |

### Major Cities & Trade Hubs
Beyond Sanctuary, several major cities offer shops, inns, quests, and regional staging points:
- **New Thalos** (Zones `#600` & `#1500`, rooms `3600–3699` & `13502–13699`, levels 15–50): Largest city in Eastern Ranke, past the Eastern Mountains along the Great Road. Features *The Dancing Daemon Inn* (`#3600`), thriving commercial districts, guilds, and gateways to the **Great Eastern Desert**, **Old Thalos**, **Ultima**, **Mongolia**, and the **Ruins of Ascore**.
- **Mordilnia** (Zone `#1760`, rooms `17501–18499`, levels 30–50): A lively southwestern trade town reached through the Haon-Dor Forest; lies near **Paramor Druids** to the west and **The Realm** to the southeast.
- **Camelot** (Zone `#1000`, rooms `6510–6618`, levels 30–50): Reached via a winding trail through Haon-Dor Forest; home to Arthur, Launcelot, Merlin, and Morganna, bordering **Prydain** to the north, **Viking Hamlet** to the northeast, and **Paladin Realms** nearby.
- **Tyrsis** (Zone `#380`, rooms `2646–2816`, levels 30–50): A heavily guarded Federation-held city northeast of the Silver River past the Shire, near **Castle Mistamere**.
- **New Ofcol** (Zone `#2055`, rooms `31685–31799`, levels 20–50): Located off the Great Road; proud seat of the Golden Citadel.
- **Ice Haven / Snowmist** (Zone `#1080`, rooms `6671–6867`, levels 5–45): The lone human outpost on the frozen continent of **Frigidonia**, surrounded by the **Frozen Tundra**, **Frost Mountain**, **Mahn-Tor Keep**, and the **Frost Giant Rifts**.
- **Souk** (Zone `#960`, rooms `6223–6290`, levels 20–50): A renowned merchant city on a distant southern continent.
- **City of Dreams (Lower)** (Zone `#1585`, rooms `15100–15699`, levels 40–80): A sprawling, corrupt metropolis accessed off the **Ancient Road**.

### Major Landmasses, Seas & Outer Planes
- **Western Ranke & Haon-Dor Forest**: Just outside Sanctuary's West Gate lie the **Carnival** (north), **Chessboard**, **Saddlestream**, and the vast **Haon-Dor Forest** (`#880` / `#920`), branching into **Wild Grove**, **Quicklings**, **Monk Monastery**, **Gelfling / Skexie**, **White Citadel**, **Ancalador**, **Yggdrasil**, and the floating tethered island of **Zy'Tul**.
- **Eastern Ranke & The Great Desert**: East along the **Great Road** (`#560`) lie **New Shire** (and **Sesame Street**), **Moria**, **Arachnos**, **Castle Python**, **Malvaria**, **Undercaves**, **Ice Caves of Atavia**, **Gnome Caves**, **New Thalos**, and the sweeping **Great Eastern Desert** (`#740`), containing the **Desert Nomad Camp**, **Desert Caverns**, **Old Thalos**, **The Pyramid**, **DarkElf City (Drow)**, **Ruins of Ascore**, and **Narshe / Final Fantasy Quest**.
- **Northern Ranke & Frigidonia**: North past the **Dwarven Kingdom** lie **Orshingal**, **Fire Giant Castle**, **Cloud Giant Fortress & City**, and the icy continent of **Frigidonia** (**Ice Haven**, **Frozen Tundra**, **Frost Mountain**, **Mahn-Tor Keep**, **Frost Giant Rifts I & II**).
- **Continent of Sherranpip**: Reached by ship departing Sanctuary's Pier (`#3142–#3144`); home to **Aucan Village** along the Kong River, **Troglodyte Caves**, **Sauria**, and the high-level evil bastion of **Ghenna**.
- **Graecia & The Oceans**: Southeast past **Lycanthropia** lies the **Greek Ocean**, leading to **Greece**, **Troy**, **Hades**, **Mount Olympus**, **Constellations ("The Galaxy")**, **Underspire**, and deep beneath the waves to the **Sea Elf Kingdom** and **The Deep**.
- **Outer Planes & Mythic Realms**: The **Astral Plane** (`#1140`) serves as a travel nexus across Ranke and into **Githezai Castle**, **Xanth & Castle Roogna**, **Asgard** (over the rainbow), **The Abyss** (domain of the Demi-Lich and Kalas), **Descent to Hell**, **Cthulhu's Domain**, **Alkian Burial Ground**, **NEW Celestial Interlude**, **The Ancient Realms**, **The Realm**, and **Scotland**.

---

## Progression Guide by Level Tier

Recommended adventure paths drawn from `zonehelp` (`lib/tinyworld.hlp`) across the 125 mortal levels:

| Level Tier | Recommended Areas |
| --- | --- |
| **1–10 (Newbie)** | *Newbie Academy* (`#250`), *Carnival* (`#40`), *Chessboard* (`#200`), *Bloom County* (`#720`), *Sesame Street* (`#1480`), *Temple Annex* (`#60`), *Deadhame* (`#1940`), *Sanctuary Zoo* (`#460`). |
| **5–25 (Early)** | *The Fox Den* (`#255`), *Saddlestream* (`#1459`), *Sanctuary Graveyard* (`#520`), *Cemetary & Haunted Castle* (`#1820`), *Temple Maze* (`#1440`), *Thieves Den* (`#1290`), *Undercaves I* (`#1680`), *Castle Mistamere* (`#1780`), *New Shire* (`#160`), *Wild Grove* (`#900`), *Moria* (`#660`), *Arachnos* (`#1800`), *Aucan Village* (`#640`), *Gnome Caves* (`#2020`), *Prydain* (`#1020`), *Deadly Creatures Exhibit* (`#1390`). |
| **15–40 (Mid-Game)** | *Haon-Dor Forest* (`#880`/`#920`), *Quicklings* (`#940`), *Loring's Wood* (`#340`), *Frost Mountain* (`#280`), *Ice Caves of Atavia* (`#2060`), *Hill Giant Compound* (`#1300`), *Viking Hamlet* (`#400`), *Vidir's Keep* (`#1330`), *White Citadel* (`#2048`), *Lycanthropia* (`#1740`), *Great Eastern Desert* (`#740`), *The Pyramid* (`#840`), *Ch'Tar* (`#1720`), *Ancient Road* (`#1860`), *Sauria* (`#1900`), *Troglodyte Caves* (`#1880`). |
| **30–50 (Veteran)** | *New Thalos* (`#600`), *Old Thalos* (`#820`), *Dwarven Kingdom* (`#980`), *Camelot* (`#1000`), *Tyrsis* (`#380`), *Mordilnia* (`#1760`), *New Ofcol* (`#2055`), *Ultima* (`#2050`), *Abbarach* (`#2070`), *Greece / Hades / Mt. Olympus* (`#1520–#1560`), *Cloud & Fire Giants* (`#540`/`#580`/`#2000`), *Mahn-Tor Keep* (`#300`), *Asgard* (`#420`), *The Abyss* (`#1960`), *Yggdrasil* (`#2080`), *Astral Plane* (`#1140`), *Githezai Castle* (`#180`), *Dojo Quest* (`#680`), *Sea Elf Kingdom* (`#2040`), *Ghenna* (`#2042`), *Xanth & Castle Roogna* (`#1200–#1240`), *Constellations* (`#1400`), *Cthulhu's Domain* (`#1920`). |
| **40–100 (High-Level)** | *City of Dreams (Lower)* (`#1585`, 40–80), *Underspire* (`#1380`, 40–100), *Zy'Tul* (`#965`, 50–100), *Ruins of Ascore* (`#1581`, 70–100). |
| **80–125+ (Endgame / Epic)** | *Narshe / Final Fantasy Quest* (`#1130`/`#1990`, 80–125), *Alkian Burial Ground* (`#175`, 85–125), *Clan of the Hawk* (`#3450`, 90–125), *The Deep* (`#3470`, 95–125), *The Ancient Realms* (`#301`, 100–125), *The Realm* (`#1270`, 100–150), *Fort* (`#3399`, 120–150), *Scotland* (`#3460`, 125–150). |

---

## Complete Zone Directory (All 150 Zones)

Every zone loaded from `lib/tinyworld.zon`, ordered by its internal zone index (`0–149`, as used by `show zones`, `zreset`, and `zexit`) alongside its file `#label`, room VNUM range, populated room count, and lifespan (in game hours).

<details>
<summary><strong>Expand Full 150-Zone Table (Zones 0–149)</strong></summary>

| Idx | File `#` | Zone Name | Room Range | Rooms | Lifespan | Reset Mode |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | `#1` | System Area | `0–10` | 9 | 0h | never (swap) |
| 1 | `#40` | Carnival | `11–49` | 31 | 20h | always |
| 2 | `#60` | Temple Annex | `50–180` | 85 | 15h | always |
| 3 | `#80` | Mortal/Immortal Dwellings | `181–399` | 165 | 120h | never |
| 4 | `#100` | Ambush setup | `400–414` | 12 | 15h | ifempty |
| 5 | `#110` | Clan Nemesis | `415–480` | 13 | 5h | always |
| 6 | `#120` | Pirate Raids | `481–530` | 27 | 10h | ifempty (swap) |
| 7 | `#140` | Troy | `531–699` | 119 | 60h | always |
| 8 | `#160` | New Shire | `700–873` | 174 | 30h | always |
| 9 | `#161` | The Volcano | `874–999` | 126 | 30h | ifempty |
| 10 | `#170` | Immortal Area | `1000–1010` | 8 | 90h | never |
| 11 | `#175` | Alkian Burial Ground | `1011–1081` | 71 | 45h | ifempty |
| 12 | `#180` | Githezai Castle | `1082–1270` | 122 | 60h | ifempty |
| 13 | `#200` | Chessboard | `1271–1499` | 79 | 20h | always |
| 14 | `#220` | Tower of Sorcerery | `1500–1687` | 187 | 60h | always |
| 15 | `#240` | Monk Monastary | `1688–1749` | 50 | 60h | always |
| 16 | `#250` | Newbie Academy | `1750–1883` | 84 | 15h | always |
| 17 | `#255` | The Fox Den | `1884–1999` | 99 | 20h | always |
| 18 | `#260` | Draconian Tower | `2000–2050` | 41 | 30h | always |
| 19 | `#280` | Frost Mountain | `2051–2199` | 54 | 30h | ifempty |
| 20 | `#300` | Mahn-Tor Keep | `2200–2299` | 100 | 60h | always |
| 21 | `#301` | The Ancient Realms | `2300–2464` | 165 | 50h | always |
| 22 | `#340` | Loring's Wood | `2465–2600` | 58 | 120h | always |
| 23 | `#360` | Sanctuary New | `2601–2645` | 31 | 120h | always |
| 24 | `#380` | Tyrsis | `2646–2816` | 126 | 25h | always |
| 25 | `#400` | Viking Hamlet | `2817–2941` | 41 | 120h | always |
| 26 | `#420` | Asgard | `2942–2997` | 51 | 120h | ifempty |
| 27 | `#440` | Sanctuary Proper | `2998–3056` | 56 | 90h | always |
| 28 | `#460` | Sanctuary Zoo | `3057–3086` | 30 | 10h | always |
| 29 | `#480` | Sanctuary South | `3087–3147` | 49 | 10h | always |
| 30 | `#490` | Vulgar Unicorn | `3148–3200` | 40 | 45h | always |
| 31 | `#500` | Pancea Manor | `3201–3245` | 45 | 18h | always |
| 32 | `#505` | Great Wall | `3246–3299` | 41 | 45h | always |
| 33 | `#510` | Siralyr Birdland | `3300–3399` | 94 | 45h | always |
| 34 | `#520` | Sanctuary Graveyard | `3400–3410` | 11 | 20h | always |
| 35 | `#540` | Cloud Giant Fortress | `3411–3499` | 31 | 45h | always |
| 36 | `#560` | Great Road | `3500–3542` | 43 | 45h | always |
| 37 | `#580` | Cloud Giant City | `3543–3599` | 57 | 25h | always |
| 38 | `#600` | New Thalos | `3600–3699` | 96 | 55h | always |
| 39 | `#640` | Aucan Village | `3700–3927` | 98 | 320h | always |
| 40 | `#660` | Moria levels 1-4 | `3928–4125` | 76 | 45h | always |
| 41 | `#680` | Dojo quest | `4126–4168` | 35 | 20h | always |
| 42 | `#700` | The Mongols | `4169–4250` | 50 | 120h | always |
| 43 | `#720` | Bloom County | `4251–4999` | 165 | 90h | always |
| 44 | `#740` | Great Eastern Desert | `5000–5055` | 56 | 45h | always |
| 45 | `#760` | Desert Nomad Camp | `5056–5061` | 6 | 45h | always |
| 46 | `#780` | Desert Caverns | `5062–5075` | 13 | 45h | always |
| 47 | `#800` | DarkElf city | `5076–5153` | 51 | 25h | always |
| 48 | `#820` | Old Thalos | `5154–5299` | 59 | 95h | always |
| 49 | `#840` | The Pyramid | `5300–5549` | 50 | 135h | always |
| 50 | `#860` | Manzteca | `5550–5800` | 222 | 20h | always |
| 51 | `#880` | Haon-Dor Forest | `5801–6028` | 172 | 85h | always |
| 52 | `#900` | Wild Grove | `6029–6077` | 40 | 95h | always |
| 53 | `#920` | Haon-Dor II | `6078–6199` | 54 | 115h | always |
| 54 | `#940` | Quicklings | `6200–6222` | 21 | 90h | always |
| 55 | `#960` | Souk | `6223–6290` | 59 | 125h | always |
| 56 | `#965` | Zy'Tul | `6291–6344` | 54 | 25h | ifempty |
| 57 | `#980` | Dwarven Kingdom | `6345–6509` | 10 | 40h | always |
| 58 | `#1000` | Camelot | `6510–6618` | 20 | 60h | always |
| 59 | `#1020` | Prydain | `6619–6648` | 29 | 25h | always |
| 60 | `#1040` | AntiPaladins | `6649–6670` | 22 | 45h | always |
| 61 | `#1080` | Ice Haven | `6671–6867` | 71 | 45h | ifempty |
| 62 | `#1081` | Frozen Tundra | `6868–6999` | 132 | 120h | always |
| 63 | `#1100` | Sewers & Maze | `7000–7445` | 177 | 35h | always |
| 64 | `#1130` | Narshe | `7446–7600` | 155 | 30h | ifempty |
| 65 | `#1140` | Astral Plane | `7601–7699` | 90 | 120h | always |
| 66 | `#1160` | Frost Giant Rift II | `7700–7767` | 68 | 40h | always |
| 67 | `#1180` | Redferne's Residence | `7768–7922` | 23 | 30h | always |
| 68 | `#1190` | Orun/Sumaria | `7923–8212` | 213 | 40h | ifempty |
| 69 | `#1200` | Xanth Upper | `8213–8561` | 72 | 100h | always |
| 70 | `#1220` | Xanth Lower | `8562–8593` | 32 | 120h | always |
| 71 | `#1240` | Castle Roogna | `8594–8662` | 69 | 120h | always |
| 72 | `#1260` | Paramor Druids | `8663–8755` | 87 | 190h | always |
| 73 | `#1270` | The Realm | `8756–8853` | 98 | 30h | ifempty |
| 74 | `#1271` | The Realm Quest | `8854–8874` | 21 | 1h | never |
| 75 | `#1290` | Thieves Den | `8875–9200` | 48 | 40h | always |
| 76 | `#1300` | Hill Giant Compound | `9201–9400` | 167 | 35h | always |
| 77 | `#1330` | Vidir's Keep | `9401–9404` | 4 | 120h | always |
| 78 | `#1320` | Frost Giant Rift I | `9405–9480` | 74 | 40h | always |
| 79 | `#1340` | Thieve's Guild | `9481–9599` | 71 | 160h | always |
| 80 | `#1360` | The Battle Cage | `9600–9650` | 14 | 30h | never |
| 81 | `#1370` | Prophecy / Tanimura | `9651–9799` | 100 | 30h | ifempty |
| 82 | `#1380` | Underspire | `9800–9899` | 70 | 20h | ifempty |
| 83 | `#1390` | Deadly Creatures Exhibit | `9900–10049` | 30 | 10h | always |
| 84 | `#1400` | Constellations | `10050–10105` | 52 | 90h | always |
| 85 | `#1419` | Clan Phoenix | `10106–10250` | 19 | 910h | always |
| 86 | `#1420` | Cavernous descent | `10251–10850` | 246 | 130h | always |
| 87 | `#1440` | Temple Maze | `10851–10955` | 26 | 40h | always |
| 88 | `#1459` | Saddlestream | `10956–10999` | 44 | 30h | ifempty |
| 89 | `#1460` | Main Castle Python | `11000–11100` | 24 | 30h | always |
| 90 | `#1475` | Forbidden Sanctuary | `11101–11599` | 66 | 50h | custom (swap) |
| 91 | `#1479` | Under Construction | `11600–12525` | 116 | 45h | always |
| 92 | `#1480` | Sesame Street | `12526–12870` | 65 | 45h | always |
| 93 | `#1490` | Prototype NeverNever Land | `12871–13501` | 103 | 60h | always |
| 94 | `#1500` | New Thalos Shops/Guilds | `13502–13699` | 198 | 80h | always |
| 95 | `#1520` | Greece | `13700–13728` | 26 | 60h | always |
| 96 | `#1540` | Hades | `13729–13779` | 49 | 25h | always |
| 97 | `#1560` | Mount Olympus | `13780–13800` | 20 | 25h | always |
| 98 | `#1580` | Greek Ocean | `13801–13850` | 50 | 90h | always |
| 99 | `#1581` | Ruins of Ascore | `13851–15099` | 84 | 25h | ifempty |
| 100 | `#1585` | City Of Dreams Lower | `15100–15699` | 88 | 50h | always |
| 101 | `#1600` | Skexie | `15700–15900` | 86 | 60h | always |
| 102 | `#1620` | Gelfling | `15901–15950` | 20 | 25h | always |
| 103 | `#1640` | Malvaria & Goblin lair | `15951–16099` | 100 | 30h | always |
| 104 | `#1660` | Gypsy Village | `16100–16127` | 28 | 90h | always |
| 105 | `#1680` | Undercaves I | `16128–16299` | 123 | 30h | always |
| 106 | `#1700` | The Heour | `16300–16645` | 39 | 60h | always |
| 107 | `#1720` | Ch'Tar | `16646–16769` | 54 | 60h | always |
| 108 | `#1740` | Lythcanthropia | `16770–16999` | 58 | 65h | always |
| 109 | `#1750` | Druid's Circle | `17000–17500` | 0 | 90h | always |
| 110 | `#1760` | Mordilnia | `17501–18499` | 111 | 130h | always |
| 111 | `#1775` | NEW Celestial Interlude NEW | `18500–18585` | 86 | 45h | always |
| 112 | `#1780` | Castle Mistamere | `18586–19300` | 55 | 20h | always |
| 113 | `#1800` | Arachnos | `19301–20099` | 52 | 25h | always |
| 114 | `#1820` | Cemetary & Haunted Castle | `20100–20200` | 31 | 30h | always |
| 115 | `#1840` | Orshingal | `20201–21062` | 61 | 90h | always |
| 116 | `#1860` | Ancient Road | `21063–21199` | 100 | 40h | always |
| 117 | `#1880` | Troglodyte Caves | `21200–21268` | 69 | 30h | always |
| 118 | `#1900` | Sauria | `21269–21901` | 174 | 20h | ifempty |
| 119 | `#1920` | Cthulhu's Domain | `21902–23150` | 48 | 120h | always |
| 120 | `#1940` | Deadhame I/II | `23151–24799` | 45 | 14h | always |
| 121 | `#1960` | The Abyss | `24800–25099` | 92 | 60h | always |
| 122 | `#1980` | Paladin Realms | `25100–25200` | 26 | 120h | always |
| 123 | `#1990` | Final Fantasy Quest | `25201–25357` | 157 | 30h | ifempty |
| 124 | `#2000` | Fire Giant Castle | `25358–25575` | 69 | 20h | always |
| 125 | `#2020` | Gnome Caves | `25576–25695` | 95 | 55h | always |
| 126 | `#2040` | Sea Elf Kingdom | `25696–29652` | 109 | 55h | always |
| 127 | `#2042` | Ghenna | `29653–29799` | 100 | 45h | always |
| 128 | `#2043` | Great Korban Forest | `29800–30099` | 60 | 45h | always |
| 129 | `#2044` | Enclave | `30100–30167` | 68 | 40h | ifempty |
| 130 | `#2045` | The Abandoned Cathedral | `30168–30299` | 56 | 28h | always |
| 131 | `#2046` | DragonSpyre Level One | `30300–30399` | 100 | 45h | always |
| 132 | `#2047` | Descent to Hell | `30400–30599` | 141 | 45h | always |
| 133 | `#2048` | White Citadel | `30600–30799` | 98 | 45h | ifempty |
| 134 | `#2049` | Ancalador | `30800–31099` | 59 | 40h | always |
| 135 | `#2050` | Ultima | `31100–31684` | 185 | 90h | always |
| 136 | `#2055` | New Ofcol | `31685–31799` | 100 | 60h | always |
| 137 | `#2060` | The Ice Caves of Atavia | `31800–31950` | 49 | 32h | always |
| 138 | `#2070` | Abbarach | `31951–32081` | 80 | 39h | always |
| 139 | `#2080` | Yggdrasil | `32082–32323` | 24 | 60h | always |
| 140 | `#3399` | Fort | `32324–32411` | 88 | 120h | ifempty |
| 141 | `#3450` | Clan of the Hawk | `32412–32518` | 83 | 120h | ifempty |
| 142 | `#3460` | Scotland | `32519–33571` | 338 | 45h | ifempty |
| 143 | `#3470` | The Deep | `33572–33684` | 42 | 45h | ifempty |
| 144 | `#3480` | Quilan's CTF Zone | *(overlap)* | 0 | 999h | ifempty |
| 145 | `#3500` | New Sanctuary SE | `33400–35999` | 324 | 20h | always |
| 146 | `#3520` | Muntham House | `36000–36226` | 226 | 30h | always |
| 147 | `#3520` | Blaise's Zone (100 rooms) | `36227–36400` | 0 | 120h | never (swap) |
| 148 | `#4090` | Last Area | `36401–49899` | 0 | 120h | never (swap) |
| 149 | `#4120` | Questing Area | `49900–49999` | 102 | 120h | never (swap) |

</details>

---

## Sectors and Terrain Movement

Every room has a **sector type** (`0–11`) that controls movement point cost, travel requirements (such as boats, flying, or water breathing), spell eligibility (such as nature/wilderness spells), and the terrain label sent to the [Web Client](Web-Client-Manual.md) map via GMCP.

| Code | Builder Name | Map / `terrain` Name | Base Move Cost | Special Rules |
| --- | --- | --- | --- | --- |
| `0` | Inside | `inside` | 1 | Sheltered from weather, outdoor lightning, and disasters. |
| `1` | City | `city` | 2 | Urban streets and plazas. |
| `2` | Field | `field` | 2 | Open wilderness; valid for wilderness/nature spells. |
| `3` | Forest | `forest` | 3 | Wilderness; valid for tree/nature spells. |
| `4` | Hills | `hills` | 4 | Wilderness terrain. |
| `5` | Mountains | `mountain` | 6 | Steep wilderness terrain. |
| `6` | Water Swim | `water` | 8 | Shallow water; swimmable without a boat. |
| `7` | Water NoSwim | `river` | 10 | Deep water/rivers; requires a **boat** or **flying**. Can carry directional river currents (`speed` & `direction`). |
| `8` | Air | `air` | 2 | Mid-air rooms; requires **flying** to traverse safely. |
| `9` | Underwater | `underwater` | 20 | Submerged rooms; requires **water breathing** (or gills) to avoid drowning. |
| `10` | Desert | `desert` | 4 | Arid wasteland; valid for outdoor spells and desert recovery rules. |
| `11` | Sky | `sky` | 2 | High-altitude sky rooms; sneaking interacts with traversal rules. |

---

## Time, Calendar, and Weather

### The Thieves' World Calendar
Thieves' World runs on a deterministic game clock (`time` command):
- **1 game hour** = **75 real seconds** (300 game pulses at 4 pulses/second).
- **1 day** = **24 hours** (30 real minutes).
- **1 month** = **30 days** (15 real hours).
- **1 year** = **12 months** (360 game days = 7.5 real days).

#### Days of the Week (7-Day Cycle)
`Ilsday` · `Orulsday` · `Thurfirday` · `Eshisday` · `Falanday` · `Anensday` · `Shiprisday` *(the first day of a year is an Orulsday).*

#### Months and Seasons
| # | Month | Precipitation | Seasonal Message at Month Start |
| --- | --- | --- | --- |
| 0 | **Breen** | Snow / Blizzard | *"A biting wind blows"* |
| 1 | **Andaria** | Snow / Blizzard | *"A biting wind blows"* |
| 2 | **Moruthus** | Snow / Blizzard | *"It is very cold"* |
| 3 | **Drellan** | Snow / Blizzard | *"It is chilly outside"* |
| 4 | **Eseris** | Rain / Storm | *"It starts to get a little windy"* |
| 5 | **Sperraz** | Rain / Storm | *"The flowers start to bloom"* |
| 6 | **Hespar** | Rain / Storm | *"It is warm and humid."* |
| 7 | **Languel** | Rain / Storm | *"The air is getting chilly"* |
| 8 | **Produr** | Rain / Storm | *"The air is getting chilly"* |
| 9 | **Gethur** | Rain / Storm | *"The air is getting chilly"* |
| 10 | **Escharia** | Rain / Storm | *"The leaves start to change colors."* |
| 11 | **Volanr** | Snow / Blizzard | *"It starts to get cold"* |

### Daily Cycle & Lunar Phases
Each game day follows a fixed hourly schedule:
- **3:00 am**: The moon sets; plants grow across the world.
- **5:00 am – 6:59 am (`Rise`)**: Sunrise in the eastern horizon.
- **7:00 am – 5:59 pm (`Light`)**: Full daylight (noon peak announced at 12:00 pm).
- **6:00 pm – 7:59 pm (`Set`)**: Sunset behind the **Dragon Spine Mountains** to the west.
- **8:00 pm (`Dark`)**: Night begins; plants grow a second time.
- **10:00 pm**: Moonrise. The moon advances through a **28-day cycle** at midnight: **New** (days 1–3, 28), **Waxing** (days 4–11), **Full** (days 12–19), and **Waning** (days 20–27).

### Weather Simulation
Each game hour, barometric pressure (`960–1040`) drifts based on the current month (lower pressure equilibrium during `Gethur`, `Escharia`, and `Volanr`) and shifts sky states between four tiers:
1. **Cloudless** (`clear`)
2. **Cloudy** (`cloudy`)
3. **Raining** (`rain` in Eseris–Escharia; `snow` in Volanr–Drellan)
4. **Lightning** (`storm` in Eseris–Escharia; `blizzard` in Volanr–Drellan)

While outdoors during a **Lightning Storm**, random lightning checks occur every 25 pulses (6.25 seconds). Clerics and druids can also influence sky states with *Control Weather* and harness storms with *Call Lightning*. See [Spells and Skills](Spells-and-Skills.md).

---

## World Disasters and Pirate Raids

### Natural Disasters
On rare days (1-in-1,000 chance at the disaster's designated hour, or immediately when triggered by an immortal via `@set disaster <1–5>`), a world-wide disaster strikes. Outdoors connected players face a 1-in-1,000 chance of direct impact—**adventurers level 15 and below are always spared** by divine intervention:

| ID | Disaster | Hour | Outdoor Impact on Victims (Level > 15) |
| --- | --- | --- | --- |
| `1` | **Earthquake** | 11:00 am | `10–45` HP damage from falling debris. |
| `2` | **Volcano** | 2:00 am | `50–200` HP damage from volcanic lava/debris. |
| `3` | **Lightning Storm** | 11:00 pm | `50–150` HP, `50–150` Mana, and `50–150` Move lost. |
| `4` | **Tornado** | Midnight (24) | `50–200` Move lost and victim is hurled into another room. |
| `5` | **Dark Cloud** | 1:00 am | `100–300` Mana drained. |

### Sanctuary Pirate Raids
At **4:00 am** in-game (1-in-50 chance per difficulty tier, or triggered by a god with `@set pirate <1|2|3>`), a pirate ship can dock east of Sanctuary's **End of Pier** (room `#3144`), opening a temporary boarding exit:
- **Hard (`1`)**: Ship at room `#525` — 7 pirates land at 4 am, plus 3 reinforcements at 3 pm.
- **Easy (`2`)**: Ship at room `#527` — 5 pirates land at 4 am, plus 1 reinforcement at 3 pm.
- **Medium (`3`)**: Ship at room `#529` — 6 pirates land at 4 am, plus 2 reinforcements at 3 pm.

Throughout the day (6 am, 8 am, 1 pm, 3 pm, 5 pm), the Town Crier, Mayor, and Bank Teller shout alerts rallying defenders to the pier. At **9:00 pm**, the ship departs and the boarding exit closes; any mortal left aboard (`#525–#530`) is automatically returned to Fountain Square (`#3005`) on the next hour.

*(Occasionally at 9:00 am or 4:00 pm, the Casino owner also shouts promotions and adds gold to the Sanctuary Casino bank!)*
