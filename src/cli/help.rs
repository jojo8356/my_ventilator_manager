//! Texte d'aide affiché après `--help` (exemples concrets).

pub(super) const AFTER_HELP: &str = "\
EXEMPLES :
  ventilator-manager list                     # capteurs + ventilateurs détectés
  ventilator-manager monitor --n 20            # suivi temps réel, 20 échantillons
  sudo ventilator-manager run                   # régulation avec la config par défaut
  sudo ventilator-manager run --profile silent  # courbe silencieuse
  ventilator-manager run --simulate             # démonstration sans matériel
  sudo ventilator-manager calibrate              # mesure consigne → régime
  sudo ventilator-manager restore                 # rend tout au BIOS/EC
  sudo ventilator-manager run --listen 127.0.0.1:7654   # + API HTTP/JSON locale
  curl -s localhost:7654/status | jq .fan[0]    # lire l'état depuis n'importe quel langage
  curl -s -X POST localhost:7654/mode -d '{\"mode\":\"manual\",\"pwm\":160,\"ttl_s\":60}'
  sudo ventilator-manager run --log-format json  # journal machine-lisible (une ligne = un objet)
API INTERNE (--listen, commande `run` uniquement) :
  HTTP/1.1 + JSON, 127.0.0.1 par défaut. Toute écoute hors loopback exige un
  jeton (--api-token, --api-token-file ou $VM_API_TOKEN) ; sans jeton, le démon
  refuse de démarrer. Le jeton se transmet par l'en-tête X-Api-Token ou
  Authorization: Bearer … (jamais dans l'URL : les URL finissent dans les logs).
  GET /  /healthz  /status  /fans  /fans/{id}  /sensors  /config  /curves
      /curves/{nom}  /plan  /logs?limit=&level=
  POST /mode  /dry-run  /restore  /stop
  Corps : JSON plat ou formulaire, 16 Kio maximum. POST /stop et /restore sont
  journalisés ; /mode expire tout seul (ttl_s, 3600 s maximum).
SÉCURITÉ :
  Le démon rend les ventilateurs au BIOS à l'arrêt (Ctrl-C compris) et arme le
  watchdog `thinkpad_acpi` (retour automatique à un régime sûr même en cas de
  kill -9). Aucune configuration ne peut faire tourner un ventilateur plus vite
  que son maximum, ni le laisser à l'arrêt au-delà des seuils d'urgence.";
