"""Offline scope refusal: no server, XE session or native process is used."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import unittest


class TraceScopeTest(unittest.TestCase):
    def test_process_scope_is_exact_and_cannot_fall_back_to_broader_scope(self):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        self.assertIsNotNone(shell)
        env = dict(os.environ, IBCMD_TEST_COMMON=str(Path(__file__).resolve().parents[1] / 'lib/common.ps1'))
        script = """
            $ErrorActionPreference='Stop'; . $env:IBCMD_TEST_COMMON;
            $filters = @(1, 572, 2147483647 | ForEach-Object {
                Get-TracePredicate -DatabaseId 1 -ClientProcessId $_
            });
            $refusals = 0;
            foreach ($options in @(
                @{ ClientProcessId=572; AllDatabases=$true },
                @{ ClientProcessId=572; Predicate='sqlserver.is_system = 0' },
                @{ ClientProcessId=-1 },
                @{ ClientProcessId=0; DatabaseId=0 }
            )) {
                try { Get-TracePredicate @options | Out-Null }
                catch { $refusals++ }
            }
            @{ filters=$filters; refusals=$refusals } | ConvertTo-Json -Compress
        """
        result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-Command', script],
                                env=env, capture_output=True, text=True, encoding='utf-8', errors='replace',
                                timeout=60, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        self.assertEqual(result.returncode, 0, result.stderr)
        facts = json.loads(result.stdout)
        self.assertEqual(facts['filters'], ['sqlserver.client_pid = 1', 'sqlserver.client_pid = 572',
                                          'sqlserver.client_pid = 2147483647'])
        self.assertEqual(facts['refusals'], 4)


if __name__ == '__main__':
    unittest.main()
