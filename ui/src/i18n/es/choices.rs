//! What the person decides, in Spanish: who writes the records and how
//! often, limits, a model on this computer, permissions, erasing, and what
//! waits (writing, slider, model_ops, permissions, erase, waiting).

pub const TABLE: &[(&str, &str)] = &[
    ("[ WRITING ]", "[ ESCRITURA ]"),
    (
        "What is recorded, how often, and what agents are given",
        "Qué se registra, con qué frecuencia y qué reciben los agentes",
    ),
    ("default", "predeterminado"),
    ("Who writes the records", "Quién escribe los registros"),
    (
        "Holds from the next turn. Records already written stay",
        "Vale desde el próximo turno. Los registros ya escritos se quedan",
    ),
    ("A model", "Un modelo"),
    (
        "Turns each piece of work into decisions, lessons, fixes and a summary.",
        "Convierte cada trabajo en decisiones, lecciones, arreglos y un resumen.",
    ),
    (
        "Costs calls to the models on Models and cost.",
        "Cuesta llamadas a los modelos de Modelos y costo.",
    ),
    ("Conversations, with search words", "Conversaciones, con palabras de búsqueda"),
    (
        "Keeps what was asked and answered, failed commands and changed files. A model only adds search words.",
        "Guarda lo preguntado y respondido, los comandos fallidos y los archivos cambiados. Un modelo solo añade palabras de búsqueda.",
    ),
    ("Costs one short call for each exchange.", "Cuesta una llamada corta por cada intercambio."),
    ("Conversations, and the agent's own notes", "Conversaciones y las notas del propio agente"),
    (
        "Keeps the same, calls no model. The working agent writes down what matters itself. An experiment.",
        "Guarda lo mismo y no llama a ningún modelo. El agente que trabaja anota él mismo lo importante. Es un experimento.",
    ),
    (
        "Costs a little of the agent's own work. At most twelve notes per session, with Claude Code only. Start a new session for it to take effect.",
        "Cuesta un poco del trabajo del propio agente. Como máximo doce notas por sesión, solo con Claude Code. Empieza una sesión nueva para que surta efecto.",
    ),
    ("Conversations only", "Solo conversaciones"),
    (
        "Keeps what was asked and answered, failed commands and changed files. Calls no model.",
        "Guarda lo preguntado y respondido, los comandos fallidos y los archivos cambiados. No llama a ningún modelo.",
    ),
    ("Costs nothing.", "No cuesta nada."),
    (
        "Not kept: decisions, lessons and rules are not drawn from your work by themselves. What is recorded this way is not gone through again if you switch back.",
        "No se guarda: las decisiones, lecciones y reglas no se extraen solas de tu trabajo. Lo registrado así no se vuelve a revisar si cambias de nuevo.",
    ),
    ("How often records are written", "Con qué frecuencia se escriben los registros"),
    (
        "Rarer rounds read more turns at once. Records appear later. The end of a session and a compacted conversation do not wait.",
        "Cuanto menos frecuente, más turnos se leen a la vez y más tarde aparecen los registros. El final de una sesión y una conversación compactada no esperan.",
    ),
    ("Off: after every turn", "Desactivado: después de cada turno"),
    ("Every minute|Every {n} minutes", "Cada minuto|Cada {n} minutos"),
    ("Every hour|Every {n} hours", "Cada hora|Cada {n} horas"),
    ("minutes", "minutos"),
    ("characters", "caracteres"),
    ("calls", "llamadas"),
    ("Size of the memory block", "Tamaño del bloque de memoria"),
    (
        "What an agent is given when a session starts. A larger block has room for more of your rules (up to 4,000 characters); every new session pays for it in tokens.",
        "Lo que recibe un agente al empezar una sesión. Un bloque mayor deja sitio a más reglas tuyas (hasta 4000 caracteres); cada sesión nueva lo paga en tokens.",
    ),
    ("{n} characters, about {tokens} tokens", "{n} caracteres, unos {tokens} tokens"),
    ("Commands of helper agents that worked", "Comandos de agentes auxiliares que funcionaron"),
    (
        "Failed commands, prompts, reports and changed files are always kept. Claude Code only",
        "Los comandos fallidos, las peticiones, los informes y los archivos cambiados se guardan siempre. Solo Claude Code",
    ),
    ("Full", "Completo"),
    ("The command and what it printed.", "El comando y lo que mostró."),
    ("Short", "Breve"),
    (
        "One line with the command. What it printed is not kept.",
        "Una línea con el comando. Lo que mostró no se guarda.",
    ),
    ("Off", "Desactivado"),
    ("On", "Activado"),
    ("Nothing of it is kept.", "No se guarda nada."),
    ("Memory on moving into a project", "Memoria al pasar a otro proyecto"),
    ("Claude Code only", "Solo Claude Code"),
    (
        "An agent has the memory of the project its session began in.",
        "El agente tiene la memoria del proyecto en el que empezó su sesión.",
    ),
    (
        "When a session moves into another project, the agent is given that project's memory once, up to 1,600 characters. Each time costs tokens.",
        "Cuando una sesión pasa a otro proyecto, el agente recibe una vez su memoria, hasta 1600 caracteres. Cada vez cuesta tokens.",
    ),
    ("Not saved. A number from {min} to {max}", "No guardado. Un número de {min} a {max}"),
    ("Ollama on this computer", "Ollama en este equipo"),
    (
        "Nothing leaves this machine. Models that Ollama runs in its cloud are not accepted.",
        "Nada sale de esta máquina. No se aceptan los modelos que Ollama ejecuta en su nube.",
    ),
    (
        "Ollama does not answer on this computer (127.0.0.1:11434). Start it, or type a model's name.",
        "Ollama no responde en este equipo (127.0.0.1:11434). Inícialo o escribe el nombre de un modelo.",
    ),
    (
        "Ollama has no model on this computer yet. Get one with: ollama pull <model>",
        "Ollama aún no tiene ningún modelo en este equipo. Consigue uno con: ollama pull <model>",
    ),
    (
        "Longest time for one request, in seconds (up to 600)",
        "Tiempo máximo de una petición, en segundos (hasta 600)",
    ),
    (
        "What does not finish in time is tried again, then in smaller parts, and set aside after the third time in a row.",
        "Lo que no termina a tiempo se intenta de nuevo, luego en partes más pequeñas, y se aparta tras la tercera vez seguida.",
    ),
    (
        "Full records from local models were found less exact than those of larger ones.",
        "Los registros completos de modelos locales resultaron menos exactos que los de modelos mayores.",
    ),
    (
        "On this computer a local model is better used for search words only.",
        "En este equipo es mejor usar un modelo local solo para las palabras de búsqueda.",
    ),
    ("Settings, Who writes the records →", "Ajustes, Quién escribe los registros →"),
    (
        "Not used now: this space records without a model.",
        "Ahora no se usan: este espacio registra sin modelo.",
    ),
    ("None used", "No se usa ninguno"),
    ("This space records without a model", "Este espacio registra sin modelo"),
    ("Most calls an hour", "Máximo de llamadas por hora"),
    ("Most calls in 24 hours", "Máximo de llamadas en 24 horas"),
    (
        "Empty for no limit. What is over it waits and is worked off later.",
        "Vacío es sin límite. Lo que lo supera espera y se procesa más tarde.",
    ),
    ("No limit", "Sin límite"),
    ("{n} call an hour|{n} calls an hour", "{n} llamada por hora|{n} llamadas por hora"),
    (
        "{n} call in 24 hours|{n} calls in 24 hours",
        "{n} llamada en 24 horas|{n} llamadas en 24 horas",
    ),
    ("Limit saved", "Límite guardado"),
    (
        "Not saved. A limit is a number, or empty for no limit",
        "No guardado. Un límite es un número, o vacío para no tener límite",
    ),
    (
        "Not saved. The longest time is 1 to 600 seconds, or empty for 180",
        "No guardado. El tiempo máximo va de 1 a 600 segundos, o vacío para 180",
    ),
    ("Resting until {time}", "En pausa hasta las {time}"),
    ("24 hours", "24 horas"),
    ("Waiting", "En espera"),
    ("[ WAITING ]", "[ EN ESPERA ]"),
    (
        "{n} captured event waits for the limit of your models. It goes on at {time}, while an agent is open.|{n} captured events wait for the limit of your models. It goes on at {time}, while an agent is open.",
        "{n} evento capturado espera por el límite de tus modelos. Sigue a las {time}, si hay un agente abierto.|{n} eventos capturados esperan por el límite de tus modelos. Sigue a las {time}, si hay un agente abierto.",
    ),
    (
        "{n} captured event waits for the next round at {time}.|{n} captured events wait for the next round at {time}.",
        "{n} evento capturado espera la próxima ronda a las {time}.|{n} eventos capturados esperan la próxima ronda a las {time}.",
    ),
    ("The oldest waits since {time}.", "El más antiguo espera desde las {time}."),
    (
        "What was asked and answered is recorded already.",
        "Lo preguntado y respondido ya está registrado.",
    ),
    (
        "{n} imported record is not in this space's language and waits for a translation. Search does not find it yet.|{n} imported records are not in this space's language and wait for a translation. Search does not find them yet.",
        "{n} registro importado no está en el idioma de este espacio y espera una traducción. La búsqueda aún no lo encuentra.|{n} registros importados no están en el idioma de este espacio y esperan una traducción. La búsqueda aún no los encuentra.",
    ),
    (
        "Ask your agent to translate the waiting imported records. It uses this command:",
        "Pide a tu agente que traduzca los registros importados en espera. Usa este comando:",
    ),
    ("Update", "Actualizar"),
    ("Permissions", "Permisos"),
    (
        "Something you said reads like a lasting permission. It counts only if you say yes.",
        "Algo que dijiste parece un permiso permanente. Solo cuenta si dices que sí.",
    ),
    (
        "Not in force. Should every agent be allowed this, in every project, from now on?",
        "No está en vigor. ¿Permitirlo a todos los agentes, en todos los proyectos, de ahora en adelante?",
    ),
    (
        "In force. It was recorded without asking you. Keep it?",
        "En vigor. Se registró sin preguntarte. ¿Conservarlo?",
    ),
    ("You said no. It will not be suggested again.", "Dijiste que no. No se volverá a sugerir."),
    ("Yes, always", "Sí, siempre"),
    ("Keep", "Conservar"),
    ("Take out", "Quitar"),
    ("Allow after all", "Permitir de todos modos"),
    ("A yes replaces: {titles}", "Un sí reemplaza: {titles}"),
    ("Open the session", "Abrir la sesión"),
    ("Refused ({n})", "Rechazados ({n})"),
    (
        "{n} saved suggestion cannot be read (folder state/permissions).|{n} saved suggestions cannot be read (folder state/permissions).",
        "{n} sugerencia guardada no se puede leer (carpeta state/permissions).|{n} sugerencias guardadas no se pueden leer (carpeta state/permissions).",
    ),
    ("Erase for good…", "Borrar para siempre…"),
    ("Erase for good", "Borrar para siempre"),
    ("Erase this record for good", "Borrar este registro para siempre"),
    (
        "Delete takes the record out of every answer and can be undone; its text stays in the history. Erase removes the text itself.",
        "Eliminar saca el registro de todas las respuestas y se puede deshacer; su texto queda en el historial. Borrar quita el texto mismo.",
    ),
    (
        "Erased here, in the shared store and on your other machines after their next sync:",
        "Se borra aquí, en el almacén compartido y en tus otras máquinas tras su próxima sincronización:",
    ),
    ("{n} stored event|{n} stored events", "{n} evento guardado|{n} eventos guardados"),
    ("{n} version|{n} versions", "{n} versión|{n} versiones"),
    ("Other files:", "Otros archivos:"),
    ("These hold the same text and stay:", "Estos contienen el mismo texto y se quedan:"),
    (
        "Of the same session. They may say the same in other words, and stay:",
        "De la misma sesión. Pueden decir lo mismo con otras palabras, y se quedan:",
    ),
    (
        "A word or phrase that must go wherever it is, such as a leaked password (optional)",
        "Una palabra o frase que debe desaparecer esté donde esté, como una contraseña filtrada (opcional)",
    ),
    ("Look again", "Mirar de nuevo"),
    ("Working…", "Trabajando…"),
    (
        "This cannot be undone. Type the record's title to erase it:",
        "Esto no se puede deshacer. Escribe el título del registro para borrarlo:",
    ),
    ("Erased:", "Borrado:"),
    (
        "Out of reach: Time Machine and other backups, old versions a disk or a store's provider keeps, the agents' own transcripts, what was already sent to a model, files you made yourself, and a machine that does not sync again. A password that was in it has to be changed all the same.",
        "Fuera de alcance: Time Machine y otras copias de seguridad, versiones antiguas que guarde un disco o el proveedor del almacén, las transcripciones de los propios agentes, lo ya enviado a un modelo, archivos que hiciste tú y una máquina que no vuelva a sincronizar. Una contraseña que estuviera ahí hay que cambiarla igualmente.",
    ),
    ("Noted by the agent while it worked", "Anotado por el agente mientras trabajaba"),
    ("agent's note", "nota del agente"),
    ("Outdated", "Desactualizado"),
    (
        "Needs an update: {outdated}. Run: {repair}",
        "Hay que actualizar: {outdated}. Ejecuta: {repair}",
    ),
    ("Needs an update: {outdated}.", "Hay que actualizar: {outdated}."),
    (
        "Then press Update for Claude Code above: its instructions change.",
        "Después pulsa Actualizar en Claude Code, más arriba: sus instrucciones cambian.",
    ),
    (
        "Not in force. Should this stand as a record of {project}, where every agent reads it?",
        "No está en vigor. ¿Debe quedar como registro de {project}, donde lo lee cada agente?",
    ),
    ("from an import", "de una importación"),
    ("noted by the agent while it worked", "anotado por el agente mientras trabajaba"),
    ("from your export, written by hand", "de tu exportación, escrito a mano"),
    ("Recording without a model", "Se registra sin modelo"),
    ("[ RECORDS IN 24 H ]", "[ REGISTROS EN 24 H ]"),
    (
        "model calls: {calls}, tokens in: {input}, out: {output}",
        "llamadas al modelo: {calls}, tokens de entrada: {input}, de salida: {output}",
    ),
    (
        "{n} old session waits behind live work.|{n} old sessions wait behind live work.",
        "{n} sesión antigua espera detrás del trabajo en curso.|{n} sesiones antiguas esperan detrás del trabajo en curso.",
    ),
    ("To stop:", "Para detenerlo:"),
    (
        "Old transcripts of these sessions will not be imported again.",
        "Las transcripciones antiguas de estas sesiones no se volverán a importar.",
    ),
];
