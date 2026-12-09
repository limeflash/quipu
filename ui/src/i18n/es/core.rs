//! Spanish. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    ("Overview", "Visión general"),
    ("Records", "Registros"),
    ("Sessions", "Sesiones"),
    ("Projects", "Proyectos"),
    ("main", "principal"),
    ("backup {n}", "respaldo {n}"),
    ("switched off by hand", "desactivado manualmente"),
    ("did not answer", "no respondió"),
    (
        "Saved. The service took the key but could not answer now: {why}",
        "Guardada. El servicio aceptó la clave, pero ahora no pudo responder: {why}",
    ),
    (
        "the service gave no answer (is its key saved?)",
        "el servicio no respondió (¿está guardada su clave?)",
    ),
    ("the second opinion is not set up", "la segunda opinión no está configurada"),
    ("no model of this space has that name", "ningún modelo de este espacio tiene ese nombre"),
];
