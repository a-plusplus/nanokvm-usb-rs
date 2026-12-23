# Development & Architecture Notes

後続開発・メンテナンスに向けたアーキテクチャ設計と、プラットフォーム／ライブラリ固有の注意点をまとめています。

---

## 1. スレッド構成と低遅延設計

### 非同期 HID 送信ワーカー (`src/device/serial.rs` - `AsyncHidSender`)
- Windows の CH340 ドライバでは `serialport::flush()` (`FlushFileBuffers`) が数 ms〜十数 ms ブロックするため、UI スレッドから直接シリアル書き込みを行うと描画・マウス追従が引っかかります。
- そのため、接続時に `NanoKvmSerial` の所有権を専用スレッド `nanokvm-hid-sender` へ移譲し、`send_raw_no_flush` で送信します。
- **キュー設計**:
  - キーボード・クリック・ホイール・ホールド付きショートカット（`send_keyboard_tap`）は FIFO コマンドキューで確実に順次送信します。
  - 純粋なマウス移動は単一の `latest_mouse_move` スロットへ上書き（coalescing）し、常に最新座標のみを送信して遅延蓄積を防ぎます。
  - UI 側の移動スロットルは `8ms`（約 125Hz）とし、60Hz/120Hz 描画とのビート干渉によるフレーム飛びを回避しています。

### 専用 UVC キャプチャスレッド (`src/device/camera.rs` - `NokhwaCameraDevice`)
- Windows Media Foundation (MSMF) の COM スレッド要件を満たすため、`Camera::new` 〜 `camera.frame()` はすべて専用スレッド `nanokvm-camera-capture` 内で完結させます。
- **4段階フォーマットフォールバック**:
  - `nokhwa` 0.10 の `RequestedFormatType::Closest` は指定フォーマット（MJPEG 等）のみを対象とし、一致解像度がない場合に失敗する挙動があるため、以下の順でフォールバックします：
    1. `Closest(width x height, MJPEG, fps)`
    2. `Closest(width x height, YUYV, fps)`
    3. `HighestResolution(width x height)`
    4. `AbsoluteHighestFrameRate`
- **負荷軽減のソフト側フレーム間引き & `ColorImage` 事前変換**:
  - ターゲット FPS が 60 未満（30 / 15 fps 等）の場合、カメラから高レートで届いたフレームの MJPEG ➔ RGBA デコード自体をスキップして CPU/GPU 負荷を抑えています。
  - デコード後の `egui::ColorImage` 生成もカメラワーカースレッド側で完結させ、UI スレッドでは `tex.set(frame.color_image, ...)` でゼロコピー転送する構成としています。また UI `update()` 内では GPU テクスチャ更新より先にキーボード入力を処理し、打鍵遅延を最小化しています。

---

## 2. `egui` / `egui-winit` 固有の注意点

1. **`Ctrl+C` / `Ctrl+X` / `Ctrl+V` のインターセプト**:
   - `egui-winit` はこれらの押下時に `Event::Key` を発行せず、`Event::Copy` / `Event::Cut` / `Event::Paste` へ変換して早期リターンします。
   - さらにホスト側クリップボードが空または非テキスト（画像・ファイル等）の場合、`Ctrl+V` は `Event::Paste` すら発行されません。
   - 対策として `Copy`/`Cut`/`Paste` を `C`/`X`/`V` 押下へマップしつつ、`Ctrl` 押下中に「押下記録のない `V` のキーアップ」を検知して `Ctrl+V` タップを補完送信しています。
2. **`Ctrl + スクロール` のズーム消費**:
   - `egui` は `Ctrl` 押下中のホイールを `zoom_delta` として消費し `smooth_scroll_delta.y` を `0.0` にします。対策として生の `Event::MouseWheel` の `delta.y` を直接集計しています。
3. **映像ビューポートの正確な座標正規化**:
   - `ui.centered_and_justified` を使うと `img_resp.rect` にレターボックス余白が混入し、ホストとターゲットのカーソル位置がズレます。
   - 対策として `avail_rect` 中央に `display_size` ちょうどの `video_rect` を手動計算し、`ui.painter().image(...)` と `ui.allocate_rect(video_rect, ...)` で余白を完全に除外しています。
4. **`Alt + \`` 等のショートカットと JIS 変換**:
   - `Ctrl` / `Alt` / `Win` が押下されているときは記号入力ではなくショートカット操作（`Alt+\`` の IME 切替等）であるため、US↔JIS の記号リマップをバイパスして物理キーコードをそのまま送信します。
5. **キーボードキャプチャ中のツールバー誤発火防止**:
   - `egui::Button::clicked()` はウィジェットにフォーカスが残っている状態で `Space` / `Enter` が押されると発火するため、日本語変換確定や `Tab` 移動時に `Disconnect` 等が誤作動するリスクがあります。
   - 対策としてツールバーのアクションボタンはすべて `clicked_by(egui::PointerButton::Primary)` でマウス左クリック専用に限定し、さらにライブキーボードキャプチャ中は `egui` 側のウィジェットフォーカスを自動解除しています。
6. **ペースト前 IME OFF（`paste_ime_off`）**:
   - クリップボード自動打鍵ペースト時にターゲット側 IME が ON だとローマ字入力になってしまうため、オプション有効時は打鍵開始前に冪等な IME OFF キー（`Intl5Muhenkan` / `0x8B` + `Lang2` / `0x91`）を送信してから 30ms 待機してテキストを送信します（Windows 11 の一部 IME 設定では完全制御できない場合があります）。

---

## 3. キーマップ拡張方針 (`src/keymap/`)

- 現在は `Host Layout` × `Target Layout`（US / JIS）の 4 通りを `resolve_keymap` で解決しています。
- 将来的に UK / DE / FR など他配列を追加する場合は、本体を肥大化させないため以下の拡張を推奨します：
  - ビルトインは US / JIS のみに留める。
  - 設定ディレクトリ配下（例: `layouts/*.toml`）に `base = "us"` と差分文字テーブルのみを記述した外部 TOML を配置し、起動時に動的読み込みして `Keymap` トレイト実装として差し替える。

---

## 4. クロスプラットフォーム開発メモ

- **Windows ネイティブ**: `nokhwa` の `input-native` は純 Rust の `windows` バインディング（`input-msmf`）を使用するため、追加 DLL や `libclang` なしで `cargo build --release --features full` が通ります。
- **Linux / WSL2**: `serialport` は `default-features = false` にして `libudev-dev` 依存を回避しています。`--features full`（V4L2 バックエンド）を Linux でビルドする場合は `libclang-dev` が必要です。WSL2 と Windows でワークスペースを共有する場合は `$env:CARGO_TARGET_DIR = "target-win"` を指定してビルドキャッシュ衝突を防ぎます。
