import { useState } from 'react'
import type { SshAuthMethod, SshConnectionConfig } from '../../types/ssh'
import { useSshStore } from '../../stores/sshStore'
import { fileSystemClient } from '../../services/fileSystemClient'
import type { RecentSshConnection } from '../../types/ipc'

const fieldClass =
  'w-full min-w-0 rounded border border-neutral-300 bg-white px-3 py-2 text-sm text-neutral-900 placeholder:text-neutral-500 focus:border-blue-500 focus:outline-none dark:border-neutral-600 dark:bg-neutral-800 dark:text-neutral-100 dark:placeholder:text-neutral-400 dark:focus:border-blue-400'

interface SshConnectModalProps {
  onClose: () => void
  initialValues?: Partial<RecentSshConnection>
  onConnected?: (homePath: string, config: SshConnectionConfig) => void
}

export function SshConnectModal({ onClose, initialValues, onConnected }: SshConnectModalProps): JSX.Element {
  const { connect, isConnecting, error } = useSshStore()

  const [host, setHost] = useState(initialValues?.host ?? '')
  const [port, setPort] = useState(initialValues?.port?.toString() ?? '22')
  const [username, setUsername] = useState(initialValues?.username ?? '')
  const [auth, setAuth] = useState<SshAuthMethod>(
    initialValues?.authType === 'key' ? 'privateKey' : initialValues?.authType ?? 'password'
  )
  const [password, setPassword] = useState('')
  const [privateKeyPath, setPrivateKeyPath] = useState(initialValues?.privateKeyPath ?? '')
  const [passphrase, setPassphrase] = useState('')
  const [formError, setFormError] = useState<string | null>(null)

  const handleSelectKey = async (): Promise<void> => {
    const path = await fileSystemClient.openFile()
    if (path) {
      setPrivateKeyPath(path)
    }
  }

  const validate = (): boolean => {
    if (!host.trim()) {
      setFormError('Host is required')
      return false
    }
    if (!username.trim()) {
      setFormError('Username is required')
      return false
    }
    const portNum = parseInt(port, 10)
    if (Number.isNaN(portNum) || portNum < 1 || portNum > 65535) {
      setFormError('Port must be between 1 and 65535')
      return false
    }
    if (auth === 'password' && !password) {
      setFormError('Password is required')
      return false
    }
    if (auth === 'privateKey' && !privateKeyPath) {
      setFormError('Private key is required')
      return false
    }
    setFormError(null)
    return true
  }

  const handleSubmit = async (e: React.FormEvent): Promise<void> => {
    e.preventDefault()
    if (!validate()) return

    const config: SshConnectionConfig = {
      host: host.trim(),
      port: parseInt(port, 10),
      username: username.trim(),
      auth,
      password: auth === 'password' ? password : undefined,
      privateKeyPath: auth === 'privateKey' ? privateKeyPath : undefined,
      passphrase: auth === 'privateKey' ? passphrase || undefined : undefined
    }

    try {
      const status = await connect(config)
      onConnected?.(status.homePath, config)
    } catch {
      // error is already stored in sshStore
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4">
      <div className="w-full max-w-md rounded-lg bg-white p-6 text-neutral-900 shadow-lg dark:bg-neutral-900 dark:text-neutral-100 dark:[color-scheme:dark]">
        <h2 className="mb-4 text-lg font-semibold">Connect to SSH Server</h2>

        <form onSubmit={handleSubmit} className="space-y-3">
          <div>
            <label className="mb-1 block text-xs font-medium text-neutral-600 dark:text-neutral-300">Host</label>
            <input
              type="text"
              value={host}
              onChange={(e) => setHost(e.target.value)}
              placeholder="example.com"
              className={fieldClass}
            />
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-neutral-600 dark:text-neutral-300">Port</label>
            <input
              type="text"
              value={port}
              onChange={(e) => setPort(e.target.value)}
              className={fieldClass}
            />
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-neutral-600 dark:text-neutral-300">Username</label>
            <input
              type="text"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              className={fieldClass}
            />
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-neutral-600 dark:text-neutral-300">Authentication</label>
            <select
              value={auth}
              onChange={(e) => setAuth(e.target.value as SshAuthMethod)}
              className={fieldClass}
            >
              <option value="password">Password</option>
              <option value="privateKey">Private Key</option>
              <option value="agent">SSH Agent</option>
            </select>
          </div>

          {auth === 'password' && (
            <div>
              <label className="mb-1 block text-xs font-medium text-neutral-600 dark:text-neutral-300">Password</label>
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                className={fieldClass}
              />
            </div>
          )}

          {auth === 'privateKey' && (
            <>
              <div>
                <label className="mb-1 block text-xs font-medium text-neutral-600 dark:text-neutral-300">Private Key</label>
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={privateKeyPath}
                    onChange={(e) => setPrivateKeyPath(e.target.value)}
                    placeholder="~/.ssh/id_rsa"
                    className={fieldClass}
                  />
                  <button
                    type="button"
                    onClick={handleSelectKey}
                    className="rounded border border-neutral-300 bg-white px-3 py-2 text-sm text-neutral-700 hover:bg-neutral-50 dark:border-neutral-600 dark:bg-neutral-800 dark:text-neutral-100 dark:hover:bg-neutral-700"
                  >
                    Browse
                  </button>
                </div>
              </div>
              <div>
                <label className="mb-1 block text-xs font-medium text-neutral-600 dark:text-neutral-300">Passphrase (optional)</label>
                <input
                  type="password"
                  value={passphrase}
                  onChange={(e) => setPassphrase(e.target.value)}
                  className={fieldClass}
                />
              </div>
            </>
          )}

          {(formError || error) && (
            <div className="rounded bg-red-50 p-2 text-xs text-red-600 dark:bg-red-950 dark:text-red-300">{formError || error}</div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              disabled={isConnecting}
              className="rounded px-4 py-2 text-sm text-neutral-600 dark:text-neutral-300 hover:bg-neutral-100 dark:hover:bg-neutral-800 disabled:opacity-50"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={isConnecting}
              className="rounded bg-blue-600 px-4 py-2 text-sm text-white hover:bg-blue-700 disabled:opacity-50"
            >
              {isConnecting ? 'Connecting...' : 'Connect'}
            </button>
          </div>
        </form>
      </div>
    </div>
  )
}
