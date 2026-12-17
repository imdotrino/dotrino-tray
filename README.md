# dotrino-tray

El icono en la bandeja del sistema de las piezas de escritorio de Dotrino (Linux y Windows). Lo
usan la bóveda (`dotrino-vault/desktop`) y el nodo (`dotrino-node/desktop`).

La pieza lanza su binario con `--tray` como hijo, con la entrada por tubería. El icono vive lo que
vive esa tubería: cuando la pieza se va, el icono se quita solo.

```rust
dotrino_tray::run(dotrino_tray::Tray {
    id: "dotrino-node".into(), title: "Dotrino Node".into(), status: "En marcha".into(),
    icon_png: include_bytes!("icon.png"), on_activate: None, items: vec![],
})
```

`run` devuelve `NO_TRAY_EXIT` (3) si en esta sesión no puede haber icono (sin escritorio).

Se consume por git con una revisión fija:

```toml
dotrino-tray = { git = "https://github.com/imdotrino/dotrino-tray", rev = "<commit>" }
```

## Licencia

MIT
