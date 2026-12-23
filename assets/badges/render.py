"""Round the original two-color README badges, retaining the Shields icons."""

import json
import subprocess
from html import escape
from pathlib import Path
from xml.etree import ElementTree

ICONS = Path(__file__).resolve().parent


def api(path):
    return json.loads(
        subprocess.check_output(["gh", "api", "repos/zydo/cc-switch-tui/" + path])
    )


def badge(name, label, value, color, left, right):
    width = left + right
    graphic = ""
    icon = ICONS / f"{name}.svg"
    if icon.exists():
        root = ElementTree.parse(icon).getroot()
        paths = "".join(
            f'<path d="{path.attrib["d"]}"/>' for path in root.findall("{*}path")
        )
        graphic = f'<g fill="white" transform="translate(8 5) scale(.5)">{paths}</g>'
    text = escape(value)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="22" role="img" aria-label="{label}: {text}">
  <title>{label}: {text}</title>
  <clipPath id="round"><rect width="{width}" height="22" rx="6"/></clipPath>
  <g clip-path="url(#round)">
    <rect width="{width}" height="22" fill="#1f2328"/>
    <rect x="{left}" width="{right}" height="22" fill="{color}"/>
  </g>
  <rect x=".5" y=".5" width="{width - 1}" height="21" rx="6" fill="none" stroke="#fff" stroke-opacity=".18"/>
  {graphic}
  <g font-family="Arial, sans-serif" font-weight="bold" font-size="12" fill="white" text-anchor="middle">
    <text x="{left / 2 + (8 if graphic else 0)}" y="15">{label}</text>
    <text x="{left + right / 2}" y="15">{text}</text>
  </g>
</svg>
"""


def render(result, version, license_id):
    status, color = {
        "success": ("passing", "#4b0"),
        "failure": ("failing", "#e05d44"),
        "timed_out": ("failing", "#e05d44"),
        None: ("pending", "#dfb317"),
    }.get(result, (result, "#9f9f9f"))
    return {
        "ci": badge("ci", "CI", status, color, 46, 18 + 7 * len(status)),
        "version": badge(
            "version", "Version", version, "#2563eb", 76, 16 + 7 * len(version)
        ),
        "platform": badge(
            "platform", "Platform", "Windows | macOS | Linux", "#8b5cf6", 68, 164
        ),
        "rust": badge("rust", "Built with", "Rust", "#e57324", 87, 47),
        "license": badge(
            "license", "License", license_id, "#16a34a", 78, 20 + 8 * len(license_id)
        ),
    }


if __name__ == "__main__":
    # Docs-only pushes skip CI. Keep the latest main run in that case.
    runs = api("actions/workflows/ci.yml/runs?branch=main&per_page=20")["workflow_runs"]
    run = next(r for r in runs if r["event"] in ("push", "workflow_dispatch"))
    version = api("releases/latest")["tag_name"]
    license_id = api("license")["license"]["spdx_id"]
    for name, svg in render(run["conclusion"], version, license_id).items():
        Path(f"{name}.svg").write_text(svg, encoding="utf-8")
