# BioCLIP 2 Wörterbuch-Stufen (1–3)

Lumenkorn unterstützt drei Stufen des BioCLIP-2-Wörterbuchs (`LKTA` v2, quantisierte 8-Bit-Text-Embeddings):

| Stufe | Dateiname | Umfang | Quelle |
| :--- | :--- | :--- | :--- |
| **Stufe 1** | `bioclip2-tierarten.bin` | Standard (~10.000 Arten, wie bisher) | Hugging Face (`DrayPrescot/bioclip2-onnx`) |
| **Stufe 2** | `bioclip2-tierarten-stufe2.bin` | Erweitert (mehr Arten weltweit) | GitHub Release `bioclip-dicts` |
| **Stufe 3** | `bioclip2-tierarten-stufe3.bin` | Vollständig (maximale Artenliste) | GitHub Release `bioclip-dicts` |

## Erzeugung von Stufe 2 und 3

1. Erweiterte Artenliste mit `fetch_inat.py` + `fetch_names.py` + `build_taxonomy.py` erzeugen.
2. Embeddings mit `text_embeddings.py` berechnen:
   ```sh
   python tools/bioclip/text_embeddings.py bioclip2-tierarten-stufe2.bin
   python tools/bioclip/text_embeddings.py bioclip2-tierarten-stufe3.bin
   ```
3. Beide `.bin`-Dateien im GitHub-Release `bioclip-dicts` (`DrayPrescot/lumenkorn`) hochladen und anschließend exakte Dateigrößen sowie SHA-256-Prüfsummen in `crates/lumenkorn-ai/src/models.rs` (`default_animals_tier2` / `default_animals_tier3`) eintragen.
