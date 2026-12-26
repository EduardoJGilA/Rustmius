# Roadmap del fork de Rustmius

**Meta:** reemplazar Termius en PC y Android, sin cuenta obligatoria y sin secretos en texto plano.

## Reglas
- Clon en `/home/mgk/Rustmius`; este roadmap se guarda ahí como `ROADMAP-FORK.md`, sin tocar el `ROADMAP.md` original.
- Una rama local por tema. Claude hace commits locales; **push, issues y PRs los haces tú**.
- Cada fase cierra con `cargo test` en verde. La UI la pruebas tú en PC: la Pi no tiene pantalla.
- Textos nuevos en inglés y francés (lo pide el proyecto), más español.

## Fase 1: Cifrar secretos locales (`feat/encrypted-vault`)
- Problema: `vault.json` y su backup guardan contraseñas, llaves privadas y passphrases en claro. `settings.json` guarda en claro la master password si activas auto-unlock.
- Cifrar el vault completo con una clave aleatoria guardada en el keyring del sistema.
- Sin keyring disponible: pedir master password al abrir. Nunca volver a texto plano en silencio.
- Reutilizar AES-256-GCM + Argon2id de `store.rs`, sin derivar la clave en cada guardado.
- Mover la contraseña de auto-unlock al keyring.
- Migrar: cifrar, releer y verificar; solo entonces borrar el vault plano, su backup y las copias `corrupted`.
- Si falla el descifrado, mostrar error y no sobrescribir: hoy un fallo de carga abre un vault vacío.
- Tests: migración, clave incorrecta, archivo dañado, migración interrumpida.

## Fase 2: Linux ARM64 (`ci/linux-arm64`)
- Agregar binario y `.deb` ARM64 al workflow de release. Compilar antes en la Pi.

## Fase 3: Jump hosts (`feat/proxy-jump`)
- Campo "conectar a través de" por host, y leer `ProxyJump` de `~/.ssh/config`.
- Verificar la host key en cada salto; detectar ciclos. Debe servir para terminal y SFTP.

## Fase 4: Túneles (`feat/port-forwarding`)
- Primero local (`-L`), después remoto (`-R`) y SOCKS (`-D`), en la pestaña que hoy está vacía.
- Escuchar en `127.0.0.1` por defecto; guardar reglas por host, con iniciar, parar y estado.

## Fase 5: Uso diario
- Snippets: guardar, buscar e insertar en la terminal; ejecutar solo con acción explícita.
- Import desde Termius: investigar primero qué deja exportar. Si no alcanza, importar CSV.
- Traducción completa al español.

## Fase 6: Core compartido (`refactor/core-crate`)
- Separar SSH, SFTP, vault y sync en un crate sin `egui`; el repintado pasa a ser un callback.
- Es el cambio que más choca con el original: conviene acordarlo antes con el autor.

## Fase 7: Android
- Prototipo: Kotlin/Compose sobre el core Rust, con una conexión y terminal usable. Si no convence, parar aquí.
- MVP: hosts, llaves, barra con Ctrl/Esc/Tab/flechas, sesión en segundo plano y sync por Gist.
- Secretos protegidos con Android Keystore y desbloqueo biométrico. Después: SFTP y túneles.

## Fuera por ahora
- iOS (requiere Mac y resolver AGPL con la App Store), Docker, monitoreo e IA.

## Al aprobar
- Clonar, guardar `ROADMAP-FORK.md`, comprobar que el proyecto compila en la Pi y empezar la Fase 1.
