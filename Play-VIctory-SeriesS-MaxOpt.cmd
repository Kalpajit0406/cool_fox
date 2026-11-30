@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem ============================================================================
rem  VIctory - Xbox Series S Maximum Optimization Profile
rem  Target Hardware: NVIDIA GeForce RTX 3050 (4GB / 6GB) / Laptop GPUs
rem  Features: Series S profile, -SkipRayWork, aggressive VRAM & frame optimizations
rem ============================================================================

rem The title's folder: VICTORY_GAME_DIR, else game_dir in victory.toml.
set "_cfg_game_dir="
if not defined VICTORY_GAME_DIR if exist "%~dp0victory.toml" (
  for /f "usebackq eol=# tokens=1,* delims==" %%A in ("%~dp0victory.toml") do (
    for /f "tokens=1" %%K in ("%%A") do if /i "%%K"=="game_dir" (
      for /f "tokens=* delims= " %%V in ("%%B") do set "_cfg_game_dir=%%~V"
    )
  )
)
if defined _cfg_game_dir set "VICTORY_GAME_DIR=%_cfg_game_dir:'=%"
if not defined VICTORY_GAME_DIR (
  echo Set VICTORY_GAME_DIR or game_dir in victory.toml to the folder containing your title executable. 1>&2
  exit /b 2
)
if not exist "%VICTORY_GAME_DIR%\game_scarlett_master.exe" (
  echo game_scarlett_master.exe not found in VICTORY_GAME_DIR: "%VICTORY_GAME_DIR%" 1>&2
  exit /b 2
)
set "runner=%~dp0target\release\victory.exe"
if not exist "%runner%" set "runner=%~dp0victory-3d-rtx-pareto-residency.exe"
if not exist "%runner%" (
  echo victory.exe not found: build it first with cargo build --release --locked -p victory ^(see README.md^). 1>&2
  exit /b 2
)

rem ----------------------------------------------------------------------------
rem  Cache, Shaders & Pipeline Warming
rem ----------------------------------------------------------------------------
if not defined VICTORY_CACHE_DIR set "VICTORY_CACHE_DIR=%LOCALAPPDATA%\VIctory\cache-pareto"
if not defined VICTORY_PIPELINE_WAIT_MS set "VICTORY_PIPELINE_WAIT_MS=0"
if not defined VICTORY_LIBRARY_STORE_LATER set "VICTORY_LIBRARY_STORE_LATER=1"

rem ----------------------------------------------------------------------------
rem  Series S VRAM & Card Buffer Optimization (Aggressive memory conservation)
rem ----------------------------------------------------------------------------
rem Allocate card memory only for held mip levels (saves up to 3 GB VRAM):
if not defined VICTORY_LEVELS_ON_DEMAND set "VICTORY_LEVELS_ON_DEMAND=1"
rem Reduce card-buffer thrashing and pool memory:
if not defined VICTORY_CARD_BUFFERS_MIN_KB set "VICTORY_CARD_BUFFERS_MIN_KB=4096"
if not defined VICTORY_CARD_BUFFERS_MB set "VICTORY_CARD_BUFFERS_MB=384"
if not defined VICTORY_CARD_ROOM_FOR_TARGETS_MB set "VICTORY_CARD_ROOM_FOR_TARGETS_MB=2048"
if not defined VICTORY_READBACK_POOL set "VICTORY_READBACK_POOL=1"

rem ----------------------------------------------------------------------------
rem  CPU, I/O & Streaming Performance
rem ----------------------------------------------------------------------------
rem Disable background D3D12 driver recompile threads from stalling render cores:
if not defined VICTORY_D3D12_BACKGROUND set "VICTORY_D3D12_BACKGROUND=0"
rem Balanced DirectStorage workers:
if not defined VICTORY_DSTORAGE_WORKERS set "VICTORY_DSTORAGE_WORKERS=6"
if not defined VICTORY_DSTORAGE_STAGING_MB set "VICTORY_DSTORAGE_STAGING_MB=128"
rem Buffer fills executed on GPU instead of stalling CPU:
if not defined VICTORY_CARD_STEPS set "VICTORY_CARD_STEPS=2"
rem Speculative texture uploads ahead of request:
if not defined VICTORY_UPLOAD_AHEAD set "VICTORY_UPLOAD_AHEAD=1"
if not defined VICTORY_TEXTURE_NO_WAIT set "VICTORY_TEXTURE_NO_WAIT=1"
if not defined VICTORY_EARLY_TEXTURES_MS set "VICTORY_EARLY_TEXTURES_MS=50"
if not defined VICTORY_TEXTURE_STAGE_MS set "VICTORY_TEXTURE_STAGE_MS=200"

rem ----------------------------------------------------------------------------
rem  Renderer Ports (Performance Gains)
rem ----------------------------------------------------------------------------
rem Port 6 (Write-guard lock sharing) & Port 7 (Journal splitting) save 2-5 ms/frame:
if not defined VICTORY_PORT_GUARD set "VICTORY_PORT_GUARD=1"
if not defined VICTORY_PORT_JOURNAL set "VICTORY_PORT_JOURNAL=1"
rem Optimize ray-tracing submission ordering:
if not defined VICTORY_PORT_RT set "VICTORY_PORT_RT=1"
rem Ports 1 & 5 stay off for NVIDIA 8GB and below stability:
if not defined VICTORY_PORT_CONSTANTS set "VICTORY_PORT_CONSTANTS=0"
if not defined VICTORY_PORT_CBV set "VICTORY_PORT_CBV=0"

rem ----------------------------------------------------------------------------
rem  GPU Relay & Pipeline Stability
rem ----------------------------------------------------------------------------
if not defined VICTORY_RELAY set "VICTORY_RELAY=2"
if not defined VICTORY_WIDE_BACK set "VICTORY_WIDE_BACK=1"
if not defined VICTORY_CARD_REHASH_RUNS set "VICTORY_CARD_REHASH_RUNS=1"
if not defined VICTORY_JOIN_COPIES set "VICTORY_JOIN_COPIES=1"
if not defined VICTORY_INDIRECT_WINDOW set "VICTORY_INDIRECT_WINDOW=1"
if not defined VICTORY_RELAY_COPY set "VICTORY_RELAY_COPY=1"
if not defined VICTORY_INDIRECT_BATCH set "VICTORY_INDIRECT_BATCH=2"
if not defined VICTORY_MAP_THREADS set "VICTORY_MAP_THREADS=1"
if not defined VICTORY_CARD_AWAKE set "VICTORY_CARD_AWAKE=1"
if not defined VICTORY_SHOW_AFTER set "VICTORY_SHOW_AFTER=1"
rem Safe submission on NVIDIA (prevents video & mesh glitching):
if not defined VICTORY_THIN set "VICTORY_THIN=0"
if not defined VICTORY_JOIN_PARTS set "VICTORY_JOIN_PARTS=0"
if not defined VICTORY_TEXTURE_GUARD set "VICTORY_TEXTURE_GUARD=0"

rem ----------------------------------------------------------------------------
rem  Display, Resolution & Lighting
rem ----------------------------------------------------------------------------
rem Constant even lighting prevents frame washout and NaN/Inf froxel artifacts:
if not defined VICTORY_AMBIENT set "VICTORY_AMBIENT=constant:0.8"
if not defined VICTORY_AMBIENT_AIR set "VICTORY_AMBIENT_AIR=1.5"
if not defined VICTORY_AMBIENT_MARCH set "VICTORY_AMBIENT_MARCH=1.5"
rem Target 1080p resolution with smooth 60 FPS interval:
if not defined VICTORY_OUTPUT set "VICTORY_OUTPUT=1920x1080"
if not defined VICTORY_FRAME_INTERVAL_MS set "VICTORY_FRAME_INTERVAL_MS=16.667"

rem ----------------------------------------------------------------------------
rem  Watchdog & Logging
rem ----------------------------------------------------------------------------
if not defined VICTORY_POKE set "VICTORY_POKE=b99f876b74d4a77f@71b6330:1"
if not defined VICTORY_LOG set "VICTORY_LOG=warn"
if not defined VICTORY_LOG_FILE if not defined VICTORY_LOG_DIR set "VICTORY_LOG_DIR=%~dp0logs"

rem ----------------------------------------------------------------------------
rem  Launch: Series S Profile + -SkipRayWork
rem ----------------------------------------------------------------------------
echo Starting VIctory with Series S Max Optimization Profile...
"%runner%" run "%VICTORY_GAME_DIR%\game_scarlett_master.exe" --console series-s --execute -- -SkipRayWork
exit /b %errorlevel%
