<h1 align="center">
  <img src="assets/logo.svg" alt="Logotipo de Quipu" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS y Windows" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows-d97706?style=flat-square&labelColor=1c1917">
  <img alt="Escrito en Rust 1.100" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="Licencia: MIT o Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="El núcleo de la memoria no tiene dependencias" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="Estado de la CI" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="Última versión" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="Descargas de todas las versiones" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · Español · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a></sub>
</p>

<h2 align="center">Una memoria para agentes de programación que se escribe sola.</h2>

<p align="center">
  Quipu registra lo que hacen Claude Code, Codex, OpenCode y Mistral Vibe, lo convierte en unos pocos registros en los que se puede buscar y te los devuelve en la siguiente sesión, en cualquiera de tus dispositivos. Un solo binario de Rust que usa únicamente la biblioteca estándar: sin crates, sin servidor, sin demonio. Los secretos se eliminan antes de que nada llegue al disco, y el trabajo nunca se mezcla con lo personal.
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>Descargar Quipu</ins></a> &nbsp;·&nbsp; <a href="#instalación"><ins>Instalación</ins></a> &nbsp;·&nbsp; <a href="#características"><ins>Hacer el recorrido →</ins></a></h3>

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="La página Visión general de la interfaz web local de Quipu: dos permisos que esperan respuesta, los registros por proyecto como un mapa de puntos y con qué frecuencia usaron los agentes la memoria esta semana">
  </picture>
</p>

<p align="center"><sub>Todas las imágenes de esta página proceden de un espacio de demostración (<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>).</sub></p>

> Un *quipu* es el registro inca hecho con cuerdas anudadas: memoria guardada sin escritura.

## Características

<table>
<tr>
<td width="50%" valign="middle">

### Se escribe sola

Los hooks del agente pasan a Quipu cada prompt, cada llamada a una herramienta y cada final de turno. Un drenaje en segundo plano se los entrega al modelo que elijas, que escribe unos pocos registros: decisiones, causas de errores, configuraciones, resúmenes. Nadie tiene que acordarse de guardar.

[Código →](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="La página Registros: una lista de registros, cada uno con su tipo (decisión, error o configuración), su título y su proyecto"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Una captura que nunca estorba

El hook elimina los secretos, escribe un archivo en una cola local y termina en unos pocos milisegundos. Nunca toca la red, así que un modelo lento o una conexión caída no pueden frenar al agente.

[Código →](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="La página Sesiones: un mapa de calor de la semana por día y hora y, debajo, la lista de sesiones"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Una búsqueda que explica cómo encontró cada cosa

Una sesión nueva empieza con un breve bloque de memoria; después, el agente busca mediante las herramientas MCP. La búsqueda baja por una escalera (id exacto, todas las palabras, cualquier palabra, trigramas) y etiqueta cada resultado con el paso que lo encontró.

[Código →](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="Resultados de búsqueda: cada uno muestra una vista previa del registro y una etiqueta que indica cómo se encontró"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### La misma memoria en todos tus dispositivos

Los registros viajan como paquetes sellados a través de cualquier bucket compatible con S3 o de una carpeta compartida. Se cifran de extremo a extremo con la criptografía del propio sistema operativo, de modo que el almacén solo guarda texto cifrado. Un segundo dispositivo se une con una sola cadena de vinculación.

[Código →](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="La página Dispositivos con dos dispositivos de un mismo espacio, uno marcado como macOS y otro como Windows"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Un clic por agente

`quipu ui` abre una página local para leer y gestionar la memoria. En Ajustes, pulsa Instalar para Claude Code, Codex, OpenCode, Mistral Vibe o Google Antigravity: hooks, el servidor MCP y un párrafo en las instrucciones del agente, con una copia de seguridad de lo que había.

[Código →](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="La sección Agentes de Ajustes: cinco filas para Claude Code, Codex, OpenCode, Mistral Vibe y Antigravity, cada una con un botón Instalar"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Tú decides quién escribe

Por defecto, un modelo: decisiones, lecciones, correcciones y un resumen. O guarda solo las conversaciones y no llames a ningún modelo. Cada opción muestra qué conserva de un mismo trabajo y cuánto cuesta.

[Código →](src/writer.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/writing.webp" width="100%" alt="La sección Escritura de Ajustes: cuatro opciones (un modelo; conversaciones, con palabras de búsqueda; conversaciones y las notas del propio agente; solo conversaciones) y un ejemplo de lo que se guarda"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Un permiso espera tu sí

«Súbelo directo a main», dicho una vez, no es una regla para siempre. Lo que suena a permiso duradero se aparta, ningún agente lo ve y solo empieza a valer cuando tú lo permites.

[Código →](src/permission.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/permissions.webp" width="100%" alt="La tarjeta Permisos: dos permisos sin vigencia, cada uno con las palabras de la persona, dónde valdría y los botones No permitir y Permitir"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Modelos en cadena, con límites

Los modelos se prueban de arriba abajo hasta que uno responde. Cada uno puede tener su propio límite de llamadas por hora y por día, y la página muestra cuánto se ha usado.

[Código →](src/chain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/models.webp" width="100%" alt="La página Modelos y costo: un modelo principal y otro de reserva con sus límites de llamadas, y las llamadas por día"></picture>
</td>
</tr>
</table>

Además:

- **Historial, no sobrescritura.** Los registros tienen versiones: `quipu history` lista cada versión, `quipu restore` recupera una y `quipu forget` saca un registro de todas las respuestas en todos los dispositivos y conserva su texto en el historial; `quipu erase` borra el texto en sí, para siempre.
- **Trabajo y vida personal separados por construcción.** Un *espacio* tiene su propio directorio, su clave, su almacén y su cadena de modelos. Un proceso abre exactamente uno, y cada comando recibe `--space` sin valor por defecto. Las listas de denegación (`deny_remotes`, `deny_paths`) descartan, antes de llegar al disco, los eventos de repositorios que no deben estar ahí.
- **Sesiones cerradas.** Una sesión que nombra una carpeta o un repositorio vetado queda cerrada: no recibe nada de la memoria y no se registra, haga lo que haga después. `quipu status` lista las sesiones cerradas con la hora y la regla. Una llamada que no se pudo comprobar a tiempo cierra su sesión solo hasta que un proceso propio la compruebe, por lo general en segundos. Una sesión nueva tiene la memoria de inmediato; para abrir una cerrada, su dueño pulsa *Abrir sesión* en la página Seguridad o ejecuta `quipu reopen --space <name> <session>` en una terminal. Lejos de la computadora se puede hacer desde el teléfono: conecta en la misma página un bot de Telegram tuyo, que avisa cuando una sesión se cierra y la abre cuando tú lo dices. A Telegram no va ninguna ruta, proyecto ni texto del trabajo.
- **Cero crates en la memoria.** El almacenamiento, el índice, la búsqueda de texto completo, JSON, el servidor MCP y el servidor HTTP que hay detrás de la página están escritos aquí sobre `std`. HTTPS pasa por el `curl` del sistema.
- **Ninguna criptografía escrita aquí.** El cifrado es el del sistema operativo: CommonCrypto en macOS, BCrypt (CNG) en Windows, invocados mediante `extern`. La clave es un archivo privado en la carpeta del espacio, `sync.key`. Una copia de seguridad es una copia de la carpeta `~/.quipu`, claves incluidas.
- **macOS y Windows son ciudadanos de primera.** Una prueba que pasa solo en uno de los dos es un error.

La única excepción a «cero crates» es la propia página: `ui/` es un paquete aparte (Leptos, compilado a WebAssembly) que el binario de la memoria ni enlaza ni necesita. Consulta [DEPENDENCIES.md](DEPENDENCIES.md).

## Memoria para tu propia aplicación

Quipu es para agentes de programación. Para el asistente que vive dentro de tu aplicación o tu sitio hay un módulo aparte, **[quipu-embed](https://github.com/limeflash/quipu-embed)**: un archivo WebAssembly y una fina capa de JavaScript, sin dependencias. Recuerda lo que una persona le cuenta al asistente como notas separadas, que la persona puede ver, cambiar y deshacer. Las notas viven en tu base de datos, y el modelo se llama con tu clave. Es una versión temprana: su API cambiará hasta la 1.0.

## Cifras

Cada afirmación de calidad es una cifra del banco de pruebas integrado (`quipu eval`). Estas se **midieron con sesiones reales del propio autor; el conjunto de evaluación es privado**. La referencia es la memoria que Quipu sustituyó, un fork de [engram](https://github.com/Gentleman-Programming/engram).

| | Quipu | Referencia |
|---|---|---|
| Latencia del hook, p50 / p95, Windows (Edit, 4 KB) | 8,4 / 9,4 ms | 41 / 46 ms |
| Latencia del hook, macOS, cada clase de evento | 2,5–3,9 ms p50, menos de 5 ms p95 | no medido |
| Búsqueda p95, 20 000 / 100 000 registros, Windows | 0,77 / 2,49 ms | no medido |
| Eliminación de secretos: 28 secretos sembrados × 4 puntos de entrada | 0 llegaron al disco; 0 falsos positivos de 31 | no medido |
| Recuperación: correcto / parcial / incorrecto / no encontrado | 146 / 34 / 29 / 31 de 240 | 21 / 20 / 0 / 7 de 48 |
| Auditoría de 60 registros: útiles / ruido / duplicados | 46 / 14 / 0 | 45 / 11 / 4 |
| Llamadas al modelo y tokens de entrada | 156 llamadas (1,32 por turno), 1,07 M de tokens en 118 turnos | 112 llamadas, 0,72 M de tokens al día |
| Búsqueda por palabras clave: respuesta en los 5 primeros resultados | 92 % | no medido |

Léelas con honestidad:

- **La recuperación, la auditoría y el costo no son comparables de igual a igual.** Las cifras de la referencia proceden de otro corpus y otro protocolo, así que muestran la forma, no una victoria. Las filas de Quipu son ejecuciones únicas sobre seis sesiones, con un modelo barato escribiendo y uno más potente evaluando. Quipu dio más respuestas incorrectas que la referencia; la mayoría son datos obsoletos.
- **La latencia del hook** en Windows se midió con el antivirus en tiempo real activado. La cifra de la referencia se tomó antes, no en paralelo.
- **Ahorro de tokens, una primera cifra.** Un agente que respondió 27 preguntas solo con la memoria usó cerca de la mitad de los tokens que el mismo agente con solo los archivos del proyecto (3515 frente a 7181 de media) y acertó al menos igual de a menudo (13 frente a 11 correctas). Una ejecución, un modelo de agente barato, dos proyectos: no es un veredicto.

Los protocolos, cada brazo del experimento y las salvedades están en [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness). Una comparación directa en un benchmark público está planificada, pero no se ha ejecutado: [docs/benchmarks.md](docs/benchmarks.md).

## Instalación

**macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

El script descarga la última [versión](https://github.com/limeflash/quipu/releases), la comprueba con `SHA256SUMS.txt` antes de instalar nada, coloca `quipu` y su página en `~/.local/bin` (`%USERPROFILE%\.local\bin`) y crea el espacio `personal`.

**O deja que lo haga tu agente.** Dile a Claude Code, Codex, OpenCode o Vibe:

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

Instala el programa, conecta los agentes que nombres y te deja escribir a ti la clave del modelo en la página.

### ¿Es segura la descarga?

- Cada versión la compila [GitHub Actions](.github/workflows/release.yml) a partir del commit etiquetado, a la vista de todos, y no se sube nada más.
- `SHA256SUMS.txt` lista la suma de cada archivo; los scripts de instalación rechazan una descarga que no coincida.
- Cada archivo lleva una atestación de compilación firmada: `gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu` demuestra que procede del workflow de este repositorio.
- Cada archivo se analiza con VirusTotal al publicarse; los enlaces a los informes están en las notas de la versión.
- Los binarios todavía no están firmados con un certificado de pago, así que Windows SmartScreen puede mostrar una advertencia la primera vez que se ejecuten.

<details>
<summary><b>Compilar desde el código fuente</b></summary>

Necesitas Rust 1.100 y, para la página web, `trunk` con el objetivo `wasm32-unknown-unknown`.

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
```

**macOS**

```sh
cargo build --release
(cd ui && trunk build --release)
mkdir -p ~/.local/bin
rm -f ~/.local/bin/quipu && cp target/release/quipu ~/.local/bin/ && codesign -s - -f ~/.local/bin/quipu
rm -rf ~/.local/bin/ui && cp -R ui/dist ~/.local/bin/ui
```

Borra antes de copiar: sobrescribir un binario firmado en su sitio hace que el sistema lo mate sin avisar.

**Windows** (PowerShell)

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

Añade `~/.local/bin` (`%USERPROFILE%\.local\bin`) al `PATH`. Los archivos de la página están en `ui/`, junto al binario.

</details>

**Configuración**

```sh
quipu ui --space personal
```

La página se abre en el navegador. En Ajustes, pulsa **Instalar** para cada agente que uses y configura ahí también el modelo y su clave. Desde una terminal, `quipu install <agent> --space personal` hace lo mismo (`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), y `quipu agents --space personal` muestra lo que está conectado.

| Agente | Qué conecta Instalar |
|---|---|
| Claude Code | hooks, el servidor MCP, un párrafo en `CLAUDE.md` |
| Codex | hooks, el servidor MCP, un párrafo en `AGENTS.md` |
| OpenCode | un plugin, el servidor MCP, un párrafo en `AGENTS.md` |
| Mistral Vibe | hooks, el servidor MCP, un párrafo en `AGENTS.md` |
| Google Antigravity | hooks, el servidor MCP, un párrafo en `GEMINI.md`; las respuestas del agente no se capturan ([qué y por qué](docs/antigravity.md)) |

`quipu setup --space personal` imprime esos mismos ajustes y no cambia nada, por si prefieres editar tú mismo la configuración del agente. Para añadir un segundo dispositivo, ejecuta `quipu pair show` en el primero y `quipu pair join` en el segundo.

## Comandos

Cada comando acepta `--space <name>`. `quipu` sin argumentos imprime el uso completo.

| Comando | Qué hace |
|---|---|
| `init` | crea un espacio |
| `ui [--port N] [--no-open]` | abre la memoria en el navegador; solo local |
| `install <agent>` · `uninstall <agent>` · `agents` | conecta un agente (`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), lo desconecta de nuevo, lista lo que está conectado |
| `setup` | imprime los ajustes que conectan un agente; no cambia nada |
| `status` · `probe` | lo que está en espera y lo escrito; hace ping a cada backend de modelos |
| `search [--project K] [--strict] [--limit N] [--json] <query>` | busca registros; indica cómo se encontró cada resultado |
| `get <id>` · `history <id>` | un registro completo; todas sus versiones |
| `restore <id> [--version N]` · `forget <id>` | hace vigente una versión anterior; saca un registro de todas las respuestas |
| `permissions [<id>]` | lo que espera tu sí; con un id, pregunta en una terminal si permitirlo |
| `erase <id> [--keep ID,ID]` | borra para siempre el texto de un registro: sus versiones y los intercambios, resúmenes y eventos guardados que lo contienen, aquí, en el almacén compartido y en los demás dispositivos. Antes lo muestra todo y pregunta en una terminal. No alcanza las copias de seguridad ni las transcripciones propias de los agentes |
| `add --kind … --title … --what …` | escribe un registro a mano (con los secretos eliminados como cualquier otro) |
| `move --project <host/owner/repo> <session>…` | archiva bajo un proyecto los registros sin proyecto de una sesión |
| `sync` · `store check` | publica y recoge paquetes; prueba el almacén |
| `pair show` · `pair join` · `rotate --yes` | deja que otro dispositivo se una al espacio; emite una clave nueva |
| `reindex` | reconstruye el índice de búsqueda a partir del diario |
| `import engram <export.json>` | importa una memoria de engram desde su propia exportación |
| `import recallium [--map FILE] [--dry-run]` | trae las memorias de un Recallium que se ejecuta en este dispositivo ([guía para un agente](docs/MOVE-FROM-RECALLIUM.md)) |
| `import translate --next <n>` · `--apply <file>` · `--keep <id>…` | los registros que no están en el idioma del espacio esperan traducción: pedir un lote, devolverlo traducido y dejar entrar algunos tal como están |
| `export --out <file>` · `import quipu <file> [--own]` | los registros actuales a un archivo de texto plano, uno por línea, y de vuelta; `--own` mantiene como tuyo lo que escribiste a mano |
| `hook <agent>` · `context` · `mcp` · `remind` | lo que llaman los agentes: captura, el bloque de inicio de sesión, el servidor MCP (stdio), una pista opcional en el prompt |
| `drain [--dry-run]` | convierte los eventos en cola en registros (normalmente arranca solo) |
| `eval …` | el banco de pruebas: latencia, eliminación de secretos, calidad, recuperación, costo |
| `version` | imprime la versión |

## Cómo funciona

```mermaid
flowchart LR
    A[Coding agent] -- hooks --> H["quipu hook<br/>redact, no network"]
    H --> S[(spool)]
    S --> D["drain<br/>model chain"]
    D --> L[("log<br/>append-only")]
    L --> I[(index)]
    I --> M["MCP tools<br/>mem_search, mem_get, …"]
    I --> C["session start<br/>&lt;quipu-memory&gt; block"]
    I --> U["quipu ui<br/>local web page"]
    M --> A
    C --> A
    L <-- "sealed packs" --> B[("S3 bucket or folder<br/>ciphertext only")]
    B <--> O[other machine]
```

1. **Captura.** `quipu hook` lee una carga útil de hook, elimina los secretos, escribe un archivo en la cola y termina.
2. **Escritura.** Al final de un turno, un drenaje independiente envía los eventos en cola por la cadena de modelos del espacio, pasando de un backend al siguiente si uno falla. Lo que escribe el modelo se valida, se vuelve a depurar de secretos y se añade al diario; un registro que ya existe recibe una versión nueva en lugar de un duplicado.
3. **Recuperación.** `quipu context` imprime el bloque `<quipu-memory>` al iniciar la sesión. `quipu mcp` ofrece las herramientas de lectura: `mem_search`, `mem_get`, `mem_timeline`, `mem_projects`, `mem_status`; en un espacio con `writer = agent`, también `mem_note`, con la que el agente guarda una nota. Los registros vuelven como datos delimitados y etiquetados, solo dentro del proyecto al que pertenecen.
4. **Sincronización.** Un espacio con almacén y clave publica tras un drenaje y recoge los paquetes de los demás dispositivos al iniciar la sesión y cada cinco minutos mientras hay un agente abierto.

## Diseño

- [docs/DESIGN.md](docs/DESIGN.md): el diseño, cada decisión con su fuente y lo que se descartó; el banco de pruebas y cada medición
- [docs/PLAN.md](docs/PLAN.md): el plan de investigación y las referencias
- [docs/benchmarks.md](docs/benchmarks.md): el plan de una comparación directa en benchmarks públicos
- [docs/UI.md](docs/UI.md): la página web
- [DEPENDENCIES.md](DEPENDENCIES.md): por qué no hay crates, y las excepciones
- [ROADMAP.md](ROADMAP.md): lo que está hecho y lo que viene

## Créditos

No se copió código de ninguno de ellos. Sí se tomaron ideas, y cada nota indica qué se tomó, qué se dejó y por qué:

- [engram](https://github.com/Gentleman-Programming/engram): el binario único, las herramientas MCP de lectura, los upserts por tema, la búsqueda por capas ([docs/engram.md](docs/engram.md))
- [Honcho](https://github.com/plastic-labs/honcho): registros sobre el usuario, consolidación en segundo plano, protocolos de evaluación ([docs/honcho.md](docs/honcho.md))
- [gbrain](https://github.com/garrytan/gbrain): niveles de confianza para registros creados a partir de texto externo ([docs/gbrain.md](docs/gbrain.md))
- [mem0](https://github.com/mem0ai/mem0): historial de solo añadir en lugar de borrar ([docs/mem0.md](docs/mem0.md))

## Contribuir

Consulta [CONTRIBUTING.md](CONTRIBUTING.md). La versión corta: solo `std`, sin crates en la memoria; sin criptografía escrita aquí; las pruebas pasan tanto en macOS como en Windows; una afirmación sobre calidad viene con la cifra que la respalda.

## Licencia

Licenciado, a tu elección, bajo la Licencia Apache 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) o la MIT ([LICENSE-MIT](LICENSE-MIT)).
