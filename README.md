# nanokvm-usb-rs

**Sipeed NanoKVM-USB** 向けの超軽量・低遅延なデスクトップクライアント（Rust製）です。

公式の Electron 製クライアントを置き換えることを目的としており、外部 DLL に依存しない **単体バイナリ（Windows `.exe`）** として軽快に動作します。将来の Linux / macOS 展開も見据えたクロスプラットフォーム設計・クリーンルーム実装（MIT ライセンス）を採用しています。

---

## 🌟 主な機能・特徴

- **超軽量 & 単体バイナリ配布**:
  - Electron + WebSerial を廃止し、ネイティブ Rust（`eframe` / `egui` + `glow` + `nokhwa` + `serialport`）で実装。
  - OS 標準 API のみを使用するため外部 DLL 不要。Windows リリースビルド時はコンソールウィンドウを非表示にし、`.exe` 単体で配布・起動できます。
- **UVC HDMI キャプチャ映像表示**:
  - 解像度（`1920x1080` / `1280x720` / `640x480`）およびフレームレート（`60` / `30` / `15 FPS`）の切り替えに対応（MJPEG 優先の段階的フォールバック＋ソフト側フレーム間引き＋ワーカースレッド側での `ColorImage` 事前変換による低負荷描画）。
- **低遅延・高精度 HID 入力**:
  - シリアル送信を専用ワーカースレッド（`AsyncHidSender`）へ分離し、マウス移動は最新座標のみ上書き送信、さらに UI フレーム内でキーボード入力を GPU テクスチャ転送より優先処理することで低遅延を実現。
  - 映像実サイズ（余白除外）への正確な絶対座標マッピングにより、ホストとターゲットのカーソル位置ズレを防止。
  - 最大 6 キー同時押し（6KRO）、修飾キー常時同期（`Ctrl+クリック` / `Ctrl+スクロール`）、`Ctrl+C / X / V`、`Alt+\``（IME 切替）、フォーカス喪失時の自動キー解放、キーボードキャプチャ中のツールバー誤操作防止に対応。
- **US ↔ JIS 双方向キー配列変換**:
  - `Host Layout` × `Target Layout`（US / JIS）の組み合わせを選択可能。
  - `US ➔ JIS` は実機検証済み。`JIS ➔ US` は仕様ベース実装＋単体テスト検証済みの限定サポートです。
- **実用ユーティリティ & コンパクト UI**:
  - **クリップボード自動打鍵ペースト**: ホスト側のテキストをターゲット側へ自動入力。ペースト前に IME OFF（無変換 / 英数）を自動送信してローマ字化を抑止するオプション（`paste_ime_off`）付き。
  - **マウスジグラー**: 無操作時に一定間隔（`30s` / `60s` / `120s` / `300s`）で微小な相対移動を送り、ターゲット PC のスリープを防止。
  - **ショートカット & IME 操作送信**: ホスト OS に奪われやすい `Ctrl+Alt+Del` / `Alt+Tab` / `Win` / `PrintScreen` に加え、`IME OFF (NonConvert / Muhenkan)` / `IME OFF (Lang2 / Eisu)` / `IME Toggle (Hankaku/Zenkaku)` を GUI メニュー（`Keys ▾`）から送信可能。`config.toml` で任意のショートカットも追加できます。
  - **省スペース UI & 設定永続化**: 1 段コンパクトツールバー（収納時は上部中央フローティング復元タブのみ表示）＋右側 `⚙ Settings` パネル。ポート・カメラ（名前照合）・解像度・FPS・配列・ウィンドウサイズ・ジグラー・ペースト IME OFF 設定等を TOML で自動保存・復元。
- **クリーンルーム設計 (GPL 回避)**:
  - 公式リポジトリ (`sipeed/NanoKVM-USB`: GPL-3.0) のコードは一切コピーせず、CH340 / CH9329 の公開ハードウェア仕様・通信フレームのみを参照して独自実装しています。

---

## 🏗️ アーキテクチャとモジュール構成

```text
src/
├── protocol/         # 通信プロトコル層 (CH9329 バイナリフレーム生成)
│   ├── packet.rs     # 0x57 0xAB プリアンブル、コマンド定義、8-bit チェックサム計算
│   ├── keyboard.rs   # Modifiers、HID Keycode、6KRO KeyboardReport、キー名パーサー
│   └── mouse.rs      # 相対マウス(0x05) / 絶対マウス(0x04) レポート生成
├── keymap/           # キー配列変換層
│   ├── mod.rs        # Keymap トレイト、KeyboardLayout、Host×Target 自動解決
│   ├── jis.rs        # US ホスト -> JIS ターゲット変換、JIS 文字打鍵変換
│   ├── jis_to_us.rs  # JIS ホスト -> US ターゲット逆変換（限定サポート）
│   └── us.rs         # US パススルーマッピング、US 文字打鍵変換
├── device/           # ハードウェア抽象化層
│   ├── serial.rs     # NanoKvmSerial、CH340 自動検出、非同期 HID ワーカー (AsyncHidSender)
│   └── camera.rs     # CameraDevice トレイト、nokhwa UVC キャプチャ (MJPEG優先・FPS制御)
├── config.rs         # OS 標準パスへの TOML 設定永続化・カスタムショートカット定義
├── ui/               # GUI 層 (egui / eframe)
│   ├── mod.rs
│   └── app.rs        # 1段ツールバー、Settings パネル、6KROトラッカー、映像・マウス統合
├── lib.rs            # 再利用可能なコアライブラリ
└── main.rs           # CLI / GUI 起動エントリポイント
```

---

## 🚀 ビルドと起動方法

### 1. Windows ネイティブ GUI + カメラ（推奨）

Windows PowerShell から以下を実行します（Visual Studio Build Tools + Rust が必要です）：

```powershell
# WSL2 とワークスペースを共有している場合はビルドキャッシュ衝突を避けるため指定を推奨
$env:CARGO_TARGET_DIR = "target-win"

# ビルドして起動（映像デコード性能のため --release を推奨）
cargo run --release --features full
```

#### 単体配布用 `.exe` のビルド
```powershell
$env:CARGO_TARGET_DIR = "target-win"
cargo build --release --features full
```
- 出力先: `target-win\release\nanokvm-usb-rs.exe`
- リリースビルドでは `[profile.release]` による最適化とコンソール非表示が有効になり、`.exe` 1 ファイルだけで他の Windows PC でも起動できます。

### 2. WSL2 / Linux での開発・テスト

```bash
# 単体テストの実行（プロトコル・キーマップ・非同期HIDキュー・設定・座標変換等）
cargo test

# GUI 部分のコンパイルチェック（カメラ機能なし）
cargo check --features gui
```

> ※ Linux / WSL2 で `--features full`（V4L2 バックエンド）をビルドする場合は `libclang-dev` 等のシステム依存が必要です。

---

## ⚙️ 設定ファイル (`config.toml`) とカスタムショートカット

UI 上で変更した設定は、以下の OS 標準パスへ自動的に TOML 形式で保存されます：

- **Windows**: `%APPDATA%\nanokvm-usb-rs\config.toml`
- **Linux**: `$XDG_CONFIG_HOME/nanokvm-usb-rs/config.toml`（または `~/.config/nanokvm-usb-rs/config.toml`）
- **macOS**: `~/Library/Application Support/nanokvm-usb-rs/config.toml`

`config.toml` に `[[shortcuts]]` を追記すると、上部ツールバーの `Keys ▾` メニューに任意のショートカットを追加できます：

```toml
[[shortcuts]]
label = "Win + L (Lock)"
modifiers = ["win"]
key = "L"

[[shortcuts]]
label = "Ctrl + Shift + Esc"
modifiers = ["ctrl", "shift"]
key = "Escape"
```

---

## 🛠️ CLI 診断コマンド

シリアル HID 単体の疎通確認用 CLI も備えています（引数なしで `--features gui` / `full` ビルドを起動すると GUI が立ち上がります）：

```bash
# シリアルポート一覧の表示（CH340 を自動識別）
cargo run -- --list-ports

# CH9329 チップ情報・ターゲット USB 接続状態の取得
cargo run -- --port COM7 --chip-info

# テストキー・文字列送信（デフォルト: 57600 bps / JIS ターゲット）
cargo run -- --port COM7 --test-key a
cargo run -- --port COM7 --test-key "Hello, NanoKVM!"

# 相対マウスのテスト移動
cargo run -- --port COM7 --test-mouse
```

---

## 🔍 ハードウェア接続ガイド

### ポート番号の確認方法
- **Windows**: 「デバイス マネージャー」➔「ポート (COM と LPT)」の `USB-SERIAL CH340 (COMx)` を確認（GUI では自動検出・自動選択されます）。
- **Linux**: `dmesg | grep ch341` または `ls /dev/ttyUSB*` を確認。
- **WSL2**: Windows 側で `usbipd-win` を使用してアタッチ：
  ```powershell
  usbipd list
  usbipd bind --busid <BUSID>
  usbipd attach --wsl --busid <BUSID>
  ```

### USB ポートについて
- MS2130 搭載の NanoKVM-USB で 1080p 高フレームレート・低遅延表示を得るには、**USB 3.x ポート**への接続と `--release` ビルドの使用を推奨します（USB 2.0 ポートやデバッグビルドでは FPS が低下し、画面追従に遅延が出やすくなります）。

### ボーレートについて
- NanoKVM-USB（CH340 ➔ CH9329）のデフォルトボーレートは **`57600` bps** です。
- 変更している場合は GUI の `⚙ Settings` または CLI の `--baud` オプションで切り替えてください（`57600` / `9600` / `115200`）。

---

## 📜 ライセンス

本プロジェクトは **MIT License** の下で公開されています。詳細は [LICENSE](LICENSE) を参照してください。
