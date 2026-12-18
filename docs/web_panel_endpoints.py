"""
Drop-in read-only endpoints for the VillageMC Web Control Panel (https://maps.villagemc.xyz).
Expose these two public GET routes (bypassing Cloudflare Access admin auth via a
Cloudflare Access Bypass policy for /launcher/*):
  - GET /launcher/status
  - GET /launcher/manifest

Works with FastAPI, Starlette, or standard Python HTTP servers (adapt the route decorator
to match villagemc-map-network/orchestrator/server.py).
"""

CURATED_MANIFEST = {
    "source": "remote",
    "minecraft_version": "26.3",
    "loader": "fabric",
    "server_address": "play.villagemc.xyz",
    "entries": [
        {
            "project_id": "P7dR8mSH",
            "slug": "fabric-api",
            "name": "Fabric API",
            "kind": "mod",
            "required": True,
            "description": "Core hooks and APIs required by Fabric client mods.",
        },
        {
            "project_id": "AANobbMI",
            "slug": "sodium",
            "name": "Sodium",
            "kind": "mod",
            "required": True,
            "description": "Modern rendering engine for massive FPS gains.",
        },
        {
            "project_id": "YL57xq9U",
            "slug": "iris",
            "name": "Iris Shaders",
            "kind": "mod",
            "required": True,
            "description": "High-performance shader loader built for Sodium.",
        },
        {
            "project_id": "gvQqBUqZ",
            "slug": "lithium",
            "name": "Lithium",
            "kind": "mod",
            "required": True,
            "description": "General-purpose game logic & tick optimization mod.",
        },
        {
            "project_id": "uXXizFIs",
            "slug": "ferrite-core",
            "name": "FerriteCore",
            "kind": "mod",
            "required": True,
            "description": "Reduces Minecraft memory usage dramatically.",
        },
        {
            "project_id": "NNAgCjsB",
            "slug": "entityculling",
            "name": "Entity Culling",
            "kind": "mod",
            "required": True,
            "description": "Skips rendering hidden mobs and block entities behind walls.",
        },
        {
            "project_id": "HVnmMxH1",
            "slug": "complementary-reimagined",
            "name": "Complementary Shaders - Reimagined",
            "kind": "shader",
            "required": False,
            "description": "Cozy vanilla-faithful shader pack ready for Iris.",
        },
    ],
}


def build_launcher_status(
    online: bool,
    active_world: str,
    players: list[dict],
    players_max: int = 20,
    version: str = "26.3",
) -> dict:
    """
    Returns the JSON payload expected by VillageMC Launcher's GET /launcher/status.
    Each item in `players` should be {"name": "Domestix", "uuid": "<optional-uuid>"}.
    """
    return {
        "online": online,
        "active_world": active_world,
        "motd": "VillageMC Cozy Network",
        "version": version,
        "players_online": len(players),
        "players_max": players_max,
        "players": players,
    }
