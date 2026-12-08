"""QuietComfort Ultra Headphones (1st Gen) configuration.

Read capabilities follow willu's macOS hardware report in bosectl issue #46.
Sidetone off/low/medium, multipoint off/on and the preset modes were written and
read back on firmware 1.6.7, Linux. Sidetone high has not been written.
"""

from . import parsers

RFCOMM_CHANNEL = 2
STATUS_SUPPORTED_ONLY = True
SUPPORTS_ANC_TOGGLE = False

DEVICE_INFO = {
    "name": "QuietComfort Ultra Headphones",
    "codename": "lonestarr",
    "product_id": 0x4066,
}

FEATURES = {
    "battery": {"addr": (2, 2), "parser": parsers.parse_battery},
    "firmware": {"addr": (0, 5), "parser": parsers.parse_firmware},
    "product_name": {
        "addr": (1, 2),
        "parser": parsers.parse_product_name,
        "read_only": True,
    },
    "voice_prompts": {
        "addr": (1, 3),
        "parser": parsers.parse_voice_prompts,
        "read_only": True,
    },
    "cnc": {"addr": (1, 5), "parser": parsers.parse_cnc},
    "eq": {"addr": (1, 7), "parser": parsers.parse_eq, "read_only": True},
    "multipoint": {
        "addr": (1, 10),
        "parser": parsers.parse_multipoint,
        "builder": parsers.build_toggle,
    },
    "sidetone": {
        "addr": (1, 11),
        "parser": parsers.parse_sidetone,
        "builder": parsers.build_sidetone,
    },
    "source": {"addr": (5, 1), "parser": parsers.parse_source},
    "current_mode": {"addr": (31, 3)},
}

PRESET_MODES = {
    "quiet": {"idx": 0, "description": "Quiet — full ANC"},
    "aware": {"idx": 1, "description": "Aware — transparency"},
    "immersion": {"idx": 2, "description": "Immersion — spatial audio"},
}
MODE_BY_IDX = {mode["idx"]: name for name, mode in PRESET_MODES.items()}
EDITABLE_SLOTS = []
