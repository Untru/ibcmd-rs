"""Pure connection construction only: no SQL process, server or credentials."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import unittest


class SqlConnectionTest(unittest.TestCase):
    def run_ps(self, body, password=None):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        self.assertIsNotNone(shell, 'PowerShell is required for capture connection controls')
        env = dict(os.environ, IBCMD_TEST_COMMON=str(Path(__file__).resolve().parents[1] / 'lib/common.ps1'))
        env.pop('IBCMD_TRACE_SYNTHETIC_PASSWORD', None)
        if password is not None:
            env['IBCMD_TRACE_SYNTHETIC_PASSWORD'] = password
        result = subprocess.run(
            [shell, '-NoProfile', '-NonInteractive', '-Command',
             "$ErrorActionPreference='Stop'; . $env:IBCMD_TEST_COMMON; " + body],
            env=env, capture_output=True, text=True, encoding='utf-8', errors='replace',
            timeout=60, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_default_transport_is_encrypted_and_validates_certificates(self):
        result = self.run_ps("""
            $builder = [System.Data.SqlClient.SqlConnectionStringBuilder]::new(
                (Get-ConnectionString -Server 'unused;Encrypt=False' -Database 'synthetic'));
            @{ encrypted=$builder.Encrypt; trusted=$builder.TrustServerCertificate;
               integrated=$builder.IntegratedSecurity; server=$builder.DataSource } | ConvertTo-Json -Compress
        """)
        self.assertTrue(result['encrypted'])
        self.assertFalse(result['trusted'])
        self.assertTrue(result['integrated'])
        self.assertEqual(result['server'], 'unused;Encrypt=False')

    def test_explicit_certificate_trust_keeps_encryption(self):
        result = self.run_ps("""
            $builder = [System.Data.SqlClient.SqlConnectionStringBuilder]::new(
                (Get-ConnectionString -TrustServerCertificate));
            @{ encrypted=$builder.Encrypt; trusted=$builder.TrustServerCertificate } | ConvertTo-Json -Compress
        """)
        self.assertTrue(result['encrypted'])
        self.assertTrue(result['trusted'])

    def test_sql_credential_is_not_serialized_in_connection_string(self):
        result = self.run_ps("""
            $connection = New-SqlConnection -Server 'must-not-connect' -SqlUser 'synthetic-not-a-login' -SqlPasswordEnv 'IBCMD_TRACE_SYNTHETIC_PASSWORD';
            try {
                $builder = [System.Data.SqlClient.SqlConnectionStringBuilder]::new($connection.ConnectionString);
                @{ closed=($connection.State -eq 'Closed'); encrypted=$builder.Encrypt;
                   integrated=$builder.IntegratedSecurity; user=$connection.Credential.UserId;
                   readonly=$connection.Credential.Password.IsReadOnly();
                   password_length=$connection.Credential.Password.Length;
                   serialized=$connection.ConnectionString.Contains($env:IBCMD_TRACE_SYNTHETIC_PASSWORD) } |
                    ConvertTo-Json -Compress
            } finally { $connection.Dispose() }
        """, password='synthetic-not-a-password')
        self.assertTrue(result['closed'])
        self.assertTrue(result['encrypted'])
        self.assertFalse(result['integrated'])
        self.assertFalse(result['serialized'])
        self.assertTrue(result['readonly'])
        self.assertEqual(result['user'], 'synthetic-not-a-login')
        self.assertEqual(result['password_length'], len('synthetic-not-a-password'))

    def test_missing_sql_password_refuses_before_connection(self):
        result = self.run_ps("""
            try {
                $connection = New-SqlConnection -Server 'must-not-connect' -SqlUser 'synthetic-not-a-login' -SqlPasswordEnv 'IBCMD_TRACE_SYNTHETIC_PASSWORD';
                $connection.Dispose(); throw 'Missing password was accepted'
            } catch {
                if ($_.Exception.Message -notlike '*missing password environment variable*') { throw }
                @{ refused=$true } | ConvertTo-Json -Compress
            }
        """)
        self.assertTrue(result['refused'])


if __name__ == '__main__':
    unittest.main()
