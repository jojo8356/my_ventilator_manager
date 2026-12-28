# Fiche technique complète — ThinkPad T560 `20FJS03M00`

> Machine de l'utilisateur (`jojokes@debian`), relevé `fastfetch` du 27/12/2026
> croisé avec les documents officiels Lenovo/Intel et la documentation du noyau.
> Chaque valeur est marquée **[fastfetch]**, **[Lenovo]** (PSREF / liste de pièces
> FRU), **[Intel]** (ARK) ou **[noyau]** (Documentation Linux). Les points non
> vérifiables à distance sont explicitement listés en fin de fiche avec la
> commande qui permet de les confirmer sur la machine.

---

## 1. Identification

| Élément | Valeur | Source |
|---|---|---|
| Modèle | Lenovo ThinkPad T560, MTM `20FJS03M00` | [Lenovo] gamme 20FJ |
| Type | Ordinateur portable professionnel 15,6", châssis clamshell | [Lenovo] |
| Dimensions | 380,6 × 258,2 × 22,45 mm | [Lenovo] PSREF |
| Poids | 2,22 – 2,35 kg selon batterie/écran | [Lenovo] PSREF |
| Matériaux | Capot écran PPS, fond plastique renforcé fibre de verre | [Lenovo] PSREF |
| Nom d'hôte / OS | `debian`, Debian GNU/Linux 13 (trixie) x86_64 | [fastfetch] |
| Noyau | Linux `6.12.122+deb13-amd64` | [fastfetch] |
| Bureau | MATE 1.26.2, WM Marco (X11), thème BlueMenta | [fastfetch] |
| Terminal | kitty 0.45.0, police DejaVu Sans Mono 11 pt, shell zsh 5.9 | [fastfetch] |
| Paquets | 3379 (dpkg) + 4 (flatpak) | [fastfetch] |
| Locale | `fr_FR.UTF-8` | [fastfetch] |

> Le T560 a été décliné en deux jeux de référence : `20FH` et `20FJ`. Les deux
> partagent la même liste de pièces (FRU BOM « MT: 20FH, 20FJ ») — la différence
> porte sur la configuration commerciale, pas sur la carte mère.

---

## 2. Processeur et plateforme

| Élément | Valeur | Source |
|---|---|---|
| CPU | Intel Core i7-6600U (Skylake, 14 nm) | [Intel] |
| Cœurs / threads | 2 cœurs physiques / 4 threads (Hyper-Threading) | [Intel] |
| Fréquence base | 2,60 GHz | [Intel] |
| Turbo max | 3,40 GHz (2 cœurs actifs) | [Intel] |
| Cache | 4 Mo Intel Smart Cache (L3) | [Intel] |
| TDP | 15 W — cTDP *up* 25 W à 2,80 GHz, cTDP *down* 7,5 W à 800 MHz | [Intel] |
| Bus | 4 GT/s (DMI/QPI côté SoC) | [Intel] |
| Socket | FCBGA1356 (soudé), boîtier 42 × 24 mm | [Intel] |
| Tjmax (Tjunction) | **100 °C** | [Intel] |
| Jeu d'instructions | SSE4.1/4.2, AVX2, AES-NI, VT-x, VT-d, SGX (avec ME), MPX, TXT | [Intel] |
| Chipset | Plateforme Intel SoC (Skylake-U Premium PCH), pas de chipset séparé | [Lenovo] PSREF |
| Fin de support Intel | 30 septembre 2022 (fin de vie des mises à jour) | [Intel] |

Conséquences pratiques pour la ventilation :

* 15 W à dissiper dans un châssis de 22 mm avec **un seul** ensemble
  ventilateur/radiateur : le régime de croisière sous charge est typiquement
  70–85 °C, et le CPU *throttle* (limite de puissance) avant d'atteindre la Tjmax.
* La revue Notebookcheck du T560 (variante i7 + 940MX) relève que le constructeur
  autorise ~19 W en pointe, puis que la limite de 15 W s'applique au bout de
  ~30 s (fréquence stabilisée ~2,7 GHz) : c'est le **comportement thermique
  attendu**, pas une panne. [Notebookcheck]
* Autrement dit : une courbe de ventilation bien réglée améliore le **bruit** et
  le **confort**, pas la puissance maximale du CPU.

---

## 3. Mémoire

| Élément | Valeur | Source |
|---|---|---|
| Mémoire utilisée | 4,24 Gio / 31,21 Gio au moment du relevé (14 %) | [fastfetch] |
| Configuration déduite | 2 × 16 Gio | [fastfetch] |
| Type | DDR3L-1600 (PC3-12800), non-parité, SO-DIMM 204 broches | [Lenovo] PSREF |
| Canaux | Double canal (2 sockets SO-DIMM) | [Lenovo] PSREF |
| Maximum officiel | 32 Go | [Lenovo] PSREF + [Intel] |
| Support mémoire CPU | DDR4-2133, LPDDR3-1866, DDR3L-1600 — la carte T560 n'expose que du DDR3L | [Intel] + [Lenovo] |
| Swap | 977 Mio, 0 % utilisé | [fastfetch] |

> 31,21 Gio visibles = 32 Go moins ce que réserve le firmware graphique. Le
> « 32 Go max » de Lenovo correspond donc bien à 2 × 16 Go : la machine est au
> maximum. Les 16 Go par barrette en DDR3L sont hors du tableau de compatibilité
> officiel de certains revendeurs (qui annoncent 8 Go max par slot), mais
> fonctionnent puisque le contrôleur mémoire du i7-6600U adresse 32 Go. [Intel]

---

## 4. Graphique et écran

| Élément | Valeur | Source |
|---|---|---|
| GPU | Intel HD Graphics 520 (intégré, **pas** de GeForce 940MX sur cette machine) | [fastfetch] + [Intel] |
| Fréquence GPU | 300 MHz → 1,05 GHz | [Intel] |
| Mémoire graphique | jusqu'à 32 Go partagés | [Intel] |
| Écran détecté | `BOE0630`, 1920 × 1080 @ 60 Hz, 16" | [fastfetch] |
| Écran (fiche modèle) | 15,6" FHD 1920×1080, IPS, anti-reflet, 250 cd/m², 16:9 | [Lenovo] PSREF |
| Sorties externes | HDMI 1.4 + Mini DisplayPort ; 3 écrans indépendants max | [Lenovo] |
| Résolution max externe | 3840×2160 @ 60 Hz (mini-DP), 4096×2160 @ 24 Hz (HDMI) | [Lenovo] |
| API | DirectX 12, OpenGL 4.5, Quick Sync | [Intel] |

Panneau BOE de 15,6" en 1920×1080 : la dalle FHD des T560 est référencée IPS,
anti-reflet, 250 nits, contraste 600:1, angles 160°. Un `BOE0630` en FHD
correspond à cette famille de dalles (le 3K, lui, est un Panasonic
`VVX16T028J00`). [Lenovo] + [Notebookcheck]

---

## 5. Stockage

| Volume | Taille | Occupation | Système de fichiers | Source |
|---|---|---|---|---|
| `/` | 27,33 Gio | 25,25 Gio (**92 %**) | ext4 | [fastfetch] |
| `/home` | 204,74 Gio | 172,25 Gio (84 %) | ext4 | [fastfetch] |

* Support physique : 2,5" SATA 6 Gb/s 7 mm **ou** M.2 PCIe NVMe 3.0 ×2 selon
  configuration. [Lenovo] PSREF
* ⚠️ **`/` est à 92 %** : c'est le premier point à traiter côté système (Debian
  recommande de rester sous 85 %) — un `apt clean` + rotation des journaux
  (`journalctl --vacuum-size=200M`) libère généralement plusieurs Go. Un disque
  plein n'a aucun effet sur la ventilation, mais casse les mises à jour et les
  journaux du démon.

---

## 6. Réseau et connectique

| Élément | Valeur | Source |
|---|---|---|
| Ethernet | `enp0s31f6`, IP locale 192.168.1.30/24 — Intel I219-V (non-vPro) ou I219-LM (vPro) | [fastfetch] + [Lenovo] |
| Wi-Fi | Intel Dual Band Wireless-AC 8260, 2×2, 802.11ac, M.2 (ou Broadcom BCM4356 selon modèle) | [Lenovo] PSREF |
| Bluetooth | 4.1, intégré au module Wi-Fi | [Lenovo] PSREF |
| WWAN | optionnel (Huawei ME906s, microSIM) | [Lenovo] |
| USB | 3 × USB 3.0 (dont 1 « Always On ») | [Lenovo] PSREF |
| Vidéo | HDMI, Mini DisplayPort | [Lenovo] |
| Audio | combo jack casque/micro, codec Realtek ALC3245, 2 × 1 W | [Lenovo] |
| Lecteur de cartes | 4-en-1 SD/SDHC/SDXC/MMC | [Lenovo] |
| Dock | connecteur dédié (série Pro/Ultra) | [Lenovo] |
| Sécurité | TPM 1.2 disc. + TPM 2.0 firmware, lecteur d'empreinte optionnel, lecteur SmartCard optionnel | [Lenovo] |

---

## 7. Alimentation et batteries

| Élément | FRU | Valeur | Source |
|---|---|---|---|
| Batterie externe | `45N1127` | 3 cellules, 23 Wh, Li-Ion (LG Chem) — amovible | [Lenovo] FRU BOM |
| Batterie interne | `45N1743` | 3 cellules, 44 Wh, Li-Ion (Sony) — intégrée | [Lenovo] FRU BOM |
| État relevé | 67 % (externe) et 88 % (interne), secteur branché | [fastfetch] |
| Capacité totale | 67 Wh (23 + 44) | [Lenovo] |
| Chargeur | 45 W (20 V) standard ; 65 W slim accepté | [Lenovo] PSREF |
| Autonomie annoncée | 13,2 h (3+3 cellules), 18 h (3+6), 22,7 h (3+6×72 Wh) — MobileMark 2014 | [Lenovo] PSREF |

> Deux batteries = deux entrées dans `upower -d` : c'est normal sur un T560
> (`BAT0` interne 44 Wh, `BAT1` externe 23 Wh). La batterie externe se change à
> chaud ; la gestion de charge (seuils 40/80 %) se règle via
> `/sys/class/power_supply/BAT*/charge_control_*_threshold` (pilote
> `thinkpad_acpi`, attributs `charge_control_*`).

---

## 8. Refroidissement : le(s) ventilateur(s)

### 8.1 Vue d'ensemble

| Élément | Valeur | Source |
|---|---|---|
| Nombre de ventilateurs | **1** (ensemble « FAN + Heatsink » solidaire du radiateur) | [Lenovo] FRU BOM |
| FRU possibles | `00UR840` (UMA, Delta) · `00UR841` (UMA, AVC) · `00UR842` (SWG/940MX, Delta) · `00UR843` (SWG/940MX, AVC) | [Lenovo] FRU BOM |
| Variante de cette machine | UMA (graphique intégré) → `00UR840` **ou** `00UR841` | [fastfetch] (pas de 940MX) |
| Pilotage | Embedded Controller (EC) via ACPI ; le BIOS applique sa propre courbe | [noyau] |
| Capteurs exposés au système | EC (`thinkpad`), `coretemp` (cœurs + package), `acpitz`, NVMe, Wi-Fi | [noyau] + machine |
| Interface de contrôle | `/proc/acpi/ibm/fan` (procfs) **ou** `pwm1`/`pwm1_enable` (hwmon `thinkpad`) | [noyau] |
| Watchdog matériel | `fan_watchdog` de 1 à 120 s (0 = désactivé) | [noyau] |

> Note importante : sur certains ThinkPad, `fan2_input` existe dans le hwmon
> `thinkpad` mais **reste à 0** s'il n'y a pas de second ventilateur — ce n'est pas
> une panne. Le T560 n'a qu'un ventilateur. [noyau]

Qui décide, et ce que le noyau peut réellement faire de ce ventilateur : voir
[`linux-et-ventilateurs.md`](linux-et-ventilateurs.md).

### 8.2 Ce que le firmware sait faire (et pas plus)

La documentation du noyau est la source de vérité ici [noyau] :

* la vitesse est pilotée par **crans** (`level 0` … `level 7`), 0 arrêtant le
  ventilateur et 7 atteignant la vitesse maximale recommandée ;
* les crans adjacents donnent souvent **le même régime** (8 crans pour, en
  pratique, 4 à 6 vitesses distinctes) ;
* `auto` rend la main à l'algorithme interne de l'EC, `full-speed` (alias
  `disengaged`) découple la régulation : le ventilateur peut alors dépasser les
  limites normales — **à n'utiliser qu'en dernier recours** ;
* l'EC met **plusieurs secondes** à réagir, et jusqu'à deux minutes pour passer
  en `full-speed` ;
* le mode manuel n'existe que si le module est chargé avec `fan_control=1` ;
* un watchdog peut ramener le ventilateur à un niveau sûr si l'espace
  utilisateur cesse d'écrire pendant 1 à 120 s.

En échelle hwmon, ces crans sont projetés sur 0..255 (≈ 36 unités par cran) :
`pwm1 = 255` correspond au cran 7, pas au mode *disengaged*. [noyau]

### 8.3 Ce qu'il faut mesurer sur la machine

Le régime exact par cran dépend du FRU monté (Delta ou AVC) et de l'état du
roulement. La commande `ventilator-manager calibrate` (voir
[`docs/ventilateurs-optimisation.md`](ventilateurs-optimisation.md)) mesure la
table `cran → tr/min` réelle ; c'est la seule façon sérieuse d'écrire une courbe.

Ordres de grandeur constatés sur cette génération (T440p/T540p/T560, 8 crans) :
cran 1 ≈ 1 700–2 100 tr/min, cran 7 ≈ 4 200–5 000 tr/min. **À vérifier par
mesure** — ces valeurs ne sont pas documentées par Lenovo.

---

## 9. Environnement logiciel

| Élément | Valeur | Source |
|---|---|---|
| Distribution | Debian 13 « trixie » | [fastfetch] |
| Noyau | 6.12 LTS (`6.12.122+deb13-amd64`) | [fastfetch] |
| Session | X11 + MATE 1.26.2 (WM Marco) | [fastfetch] |
| Uptime au relevé | 9 h 43 | [fastfetch] |
| Modules utiles | `thinkpad_acpi` (fan_control), `coretemp`, `acpi_cpufreq`/`intel_pstate` | [noyau] |

Interfaces présentes sur un tel système, par ordre de préférence, sont décrites
dans [`docs/ventilateurs-optimisation.md`](ventilateurs-optimisation.md#3-interfaces-disponibles).

---

## 10. À confirmer sur la machine (commandes)

Aucune de ces informations n'est déductible à distance de façon certaine :

```bash
# Référence exacte des barrettes et de leur vitesse
sudo dmidecode -t 17 | grep -E 'Size|Speed|Type:|Manufacturer|Part Number'

# Modèle de dalle et année de fabrication du panneau
ls /sys/class/drm/card*-*/edid && edid-decode /sys/class/drm/card*-eDP-1/edid | head -20

# Disque(s) et type de bus (SATA vs NVMe)
lsblk -o NAME,SIZE,ROTA,MODEL,TRAN

# Ventilateur : présence, tachymètre, crans disponibles
grep -H . /sys/class/hwmon/hwmon*/name
cat /proc/acpi/ibm/fan
sensors

# Module thinkpad_acpi : paramètres effectifs (fan_control doit valoir Y)
cat /sys/module/thinkpad_acpi/parameters/fan_control

# Version de firmware (EC) — utile pour comparer les comportements de courbe
sudo dmidecode -t bios | grep -E 'Version|Release Date'
```

---

## 11. Sources

* **[Lenovo]** *ThinkPad T560 Platform Specifications (PSREF)* — processeurs,
  mémoire DDR3L-1600 / 2 sockets / 32 Go, écrans HD/FHD/3K, ports, batteries,
  dimensions, matériaux.
  <https://psref.lenovo.com/syspool/Sys/PDF/ThinkPad/ThinkPad_T560/ThinkPad_T560_Spec.PDF>
* **[Lenovo] FRU BOM T560 (MT 20FH/20FJ)** — références des ensembles
  ventilateur/radiateur (`00UR840`…`00UR843`), des batteries
  (`45N1127`, `45N1743`), des planars et cartes.
  <https://download.lenovo.com/parts/ThinkPad/t560_frubom_20160119.pdf>
* **[Intel]** ARK — *Intel Core i7-6600U* : cœurs, fréquences, cache, TDP/cTDP,
  Tjmax 100 °C, DDR3L-1600 / DDR4-2133, HD 520.
  <https://www.intel.com/content/www/us/en/products/sku/88192/intel-core-i76600u-processor-4m-cache-up-to-3-40-ghz/specifications.html>
* **[noyau]** *ThinkPad ACPI Extras Driver* — crans 0–7, `auto`,
  `full-speed`/`disengaged`, latence de l'EC, `fan_watchdog` 1–120 s,
  `pwm1`/`pwm1_enable`/`fan1_input`/`fan2_input`, nécessité de `fan_control=1`.
  <https://www.kernel.org/doc/html/latest/admin-guide/laptops/thinkpad-acpi.html>
* **[Notebookcheck]** *Lenovo ThinkPad T560 (Core i7, 940MX, 3K) Review* —
  comportement du Turbo (≈19 W en pointe puis 15 W), variabilité des composants
  selon fournisseur, dalle 3K Panasonic.
  <https://www.notebookcheck.net/Lenovo-ThinkPad-T560-Core-i7-940MX-3K-Notebook-Review.167770.0.html>
* **[fastfetch]** relevé système fourni par l'utilisateur (27/12/2026).
