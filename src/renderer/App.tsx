import { useCallback, useEffect, useRef, useState } from 'react'
import { FolderOpen } from 'lucide-react'
import { useWorkspaceStore } from '../stores/workspaceStore'
import { useDocumentStore, useFileTreeStore, isImageRef } from '../stores/fileStore'
import { useSshStore } from '../stores/sshStore'
import { useUiStore } from '../stores/uiStore'
import { WorkspacePanel } from '../components/sidebar/WorkspacePanel'
import { FileTree } from '../components/sidebar/FileTree'
import { GitPanel } from '../components/git/GitPanel'
import { EditorPane } from '../components/editor/EditorPane'
import { TocPanel } from '../components/editor/TocPanel'
import type { FileRef } from '../types/file'
import { fileSystemClient } from '../services/fileSystemClient'
import { settingsClient } from '../services/settingsClient'
import { APP_CHANNELS } from '../types/ipc'
import { seedScrolls, snapshotScrolls } from '../utils/scrollMemory'
import { SettingsModal } from '../components/modals/SettingsModal'

function getDirName(filePath: string): string {
  const idx = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'))
  return idx > 0 ? filePath.slice(0, idx) : filePath
}

function getBaseName(filePath: string): string {
  return filePath.split(/[/\\]/).pop() || filePath
}

function isUnderRoot(filePath: string, rootPath: string): boolean {
  const sep =
    rootPath.endsWith('/') || rootPath.endsWith('\\') ? '' : filePath.includes('\\') ? '\\' : '/'
  return filePath.startsWith(rootPath + sep)
}

function App(): JSX.Element {
  const { workspace, activeRootId, collapsedRootIds, addLocalRoot, loadWorkspace, setActiveRoot } =
    useWorkspaceStore()
  const {
    document: currentDocument,
    documents,
    activeDocumentId,
    activateDocument,
    openDocument,
    openImageDocument
  } = useDocumentStore()
  const handleAddLocalRoot = useCallback(
    (path: string) => {
      addLocalRoot(path)
    },
    [addLocalRoot]
  )
  const activeRoot = workspace.roots.find((r) => r.id === activeRootId)
  /**
   * Reveal a freshly opened document in the sidebar: activate (and un-collapse)
   * its root, expand the folders above it, then scroll its row into view.
   * Keyboard focus stays where it was on purpose — the tree has no arrow-key
   * navigation, so stealing focus would only break typing in the editor.
   */
  const revealDocumentInTree = useCallback(async (ref: FileRef): Promise<void> => {
    const {
      workspace: current,
      activeRootId: currentRootId,
      collapsedRootIds: collapsed
    } = useWorkspaceStore.getState()
    const root = current.roots.find((r) => r.id === ref.rootId)
    if (!root) return

    if (currentRootId !== root.id) useWorkspaceStore.getState().setActiveRoot(root.id)
    if (collapsed.has(root.id)) useWorkspaceStore.getState().toggleRootCollapsed(root.id)

    try {
      await useFileTreeStore.getState().revealRef(root, ref)
    } catch (err) {
      // A dropped SSH session shouldn't stop the file from opening.
      console.error('Failed to reveal file in tree:', err)
      return
    }

    const scroll = (): boolean => {
      const row = Array.from(document.querySelectorAll<HTMLElement>('[data-tree-ref]')).find(
        (el) => el.dataset.treeRef === ref.id
      )
      if (!row) return false
      row.scrollIntoView({ block: 'nearest' })
      return true
    }

    if (!scroll()) {
      // The expanded rows commit on a later frame than the store update that
      // produced them, so wait for the row instead of guessing a delay.
      const sidebar = document.querySelector('aside')
      if (sidebar) {
        const observer = new MutationObserver(() => {
          if (scroll()) observer.disconnect()
        })
        observer.observe(sidebar, { childList: true, subtree: true })
        setTimeout(() => observer.disconnect(), 1000)
      }
    }
  }, [])

  // View ▸ Refresh File: re-read the active document from disk so content
  // written by another application shows up without reopening the tab.
  const refreshActiveDocument = useCallback(async (): Promise<void> => {
    const store = useDocumentStore.getState()
    const doc = store.document
    if (!doc) return

    if (
      doc.modified &&
      !window.confirm(`"${doc.ref.name}" has unsaved changes. Reload anyway and discard them?`)
    ) {
      return
    }

    try {
      const content =
        doc.kind === 'image'
          ? await fileSystemClient.readFileAsDataUrl(doc.ref)
          : await fileSystemClient.readFile(doc.ref)
      store.reloadDocument(doc.ref, content)
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Failed to refresh file'
      window.alert(message)
      console.error('Failed to refresh file:', err)
    }
  }, [])

  const [showSettings, setShowSettings] = useState(false)
  // Only persist once this window has actually had a document, so a fresh
  // start never overwrites the session the user has not restored yet.
  const sessionWritable = useRef(false)

  const persistReadingSession = useCallback(async (): Promise<void> => {
    const { documents: open, activeDocumentId: activeId } = useDocumentStore.getState()
    await settingsClient.set('readingSession', {
      documents: open.map((doc) => ({
        id: doc.ref.id,
        rootId: doc.ref.rootId,
        type: doc.ref.type,
        path: doc.ref.path,
        name: doc.ref.name
      })),
      activeId,
      scroll: snapshotScrolls()
    })
  }, [])

  // Tab changes, window blur and teardown are the moments worth writing to
  // disk; scroll events fire at display rate and stay in memory only.
  useEffect(() => {
    if (documents.length > 0) sessionWritable.current = true
    if (!sessionWritable.current) return
    const timer = setTimeout(() => {
      void persistReadingSession()
    }, 500)
    return () => clearTimeout(timer)
  }, [documents, activeDocumentId, persistReadingSession])

  useEffect(() => {
    const flush = (): void => {
      if (sessionWritable.current) void persistReadingSession()
    }
    // Closing the window with no unsaved edits never reaches the
    // `prompt-close` handshake (main only sends it when something is
    // modified), so `beforeunload` is what captures the last reading position.
    window.addEventListener('blur', flush)
    window.addEventListener('beforeunload', flush)
    return () => {
      window.removeEventListener('blur', flush)
      window.removeEventListener('beforeunload', flush)
    }
  }, [persistReadingSession])

  /** Reopen every document the app had open when it last closed (File ▸ Restore Last Session). */
  const restoreReadingSession = useCallback(async (): Promise<void> => {
    const session = await settingsClient.get('readingSession')
    if (!session || session.documents.length === 0) return

    seedScrolls(session.scroll)
    const already = new Set(useDocumentStore.getState().documents.map((doc) => doc.ref.id))
    const failed: string[] = []
    let restored = 0

    for (const doc of session.documents) {
      if (already.has(doc.id)) continue
      const ref: FileRef = { ...doc, isDirectory: false }
      try {
        if (isImageRef(ref)) {
          const dataUrl = await fileSystemClient.readFileAsDataUrl(ref)
          useDocumentStore.getState().openImageDocument(ref, dataUrl)
        } else {
          const content = await fileSystemClient.readFile(ref)
          useDocumentStore.getState().openDocument(ref, content)
        }
        restored += 1
      } catch (err) {
        // A deleted file or a dropped SSH session shouldn't abort the rest.
        console.error('Failed to restore document:', doc.path, err)
        failed.push(doc.name)
      }
    }

    if (session.activeId) activateDocument(session.activeId)
    if (failed.length > 0) {
      window.alert(
        `Restored ${restored} of ${session.documents.length} documents. Unavailable: ${failed.join(', ')}`
      )
    }
  }, [activateDocument])
  const [recentDirs, setRecentDirs] = useState<string[]>([])
  const [leftWidth, setLeftWidth] = useState(288)
  const [rightWidth, setRightWidth] = useState(224)
  const [gitPanelHeight, setGitPanelHeight] = useState(240)
  const [gitExpanded, setGitExpanded] = useState(true)
  const [leftVisible, setLeftVisible] = useState(true)
  const [rightVisible, setRightVisible] = useState(true)

  const handleOpenFolder = useCallback(async (): Promise<void> => {
    const path = await fileSystemClient.openFolder()
    if (path) {
      addLocalRoot(path)
    }
  }, [addLocalRoot])

  const openLocalFileByPath = useCallback(
    async (filePath: string): Promise<void> => {
      const roots = useWorkspaceStore.getState().workspace.roots
      const existingRoot = roots.find(
        (r) => r.type === 'local' && r.path && isUnderRoot(filePath, r.path)
      )

      let root = existingRoot
      if (!root) {
        const dir = getDirName(filePath)
        addLocalRoot(dir)
        root = useWorkspaceStore
          .getState()
          .workspace.roots.find((r) => r.type === 'local' && r.path === dir)
      }

      if (root) {
        setActiveRoot(root.id)
      }

      const ref: FileRef = {
        // Match the ids the file tree builds for the same path, so a file
        // opened from the dialog, a drop or the recent list is recognised as
        // the active row instead of becoming a second tab for one file.
        id: root ? `${root.id}:${filePath}` : `local:${filePath}`,
        rootId: root?.id || 'drop',
        type: 'local',
        path: filePath,
        name: getBaseName(filePath),
        isDirectory: false
      }

      if (isImageRef(ref)) {
        const dataUrl = await fileSystemClient.readFileAsDataUrl(ref)
        openImageDocument(ref, dataUrl)
      } else {
        const content = await fileSystemClient.readFile(ref)
        openDocument(ref, content)
      }
      await revealDocumentInTree(ref)
    },
    [addLocalRoot, openDocument, openImageDocument, revealDocumentInTree, setActiveRoot]
  )

  const startLeftResize = useCallback(
    (e: React.MouseEvent): void => {
      e.preventDefault()
      const startX = e.clientX
      const startWidth = leftWidth
      const minWidth = 180
      const maxWidth = 480

      const onMove = (ev: MouseEvent): void => {
        const newWidth = Math.max(minWidth, Math.min(maxWidth, startWidth + ev.clientX - startX))
        setLeftWidth(newWidth)
      }

      const onUp = (): void => {
        window.removeEventListener('mousemove', onMove)
        window.removeEventListener('mouseup', onUp)
      }

      window.addEventListener('mousemove', onMove)
      window.addEventListener('mouseup', onUp)
    },
    [leftWidth]
  )

  const startRightResize = useCallback(
    (e: React.MouseEvent): void => {
      e.preventDefault()
      const startX = e.clientX
      const startWidth = rightWidth
      const minWidth = 180
      const maxWidth = 480

      const onMove = (ev: MouseEvent): void => {
        const newWidth = Math.max(minWidth, Math.min(maxWidth, startWidth - (ev.clientX - startX)))
        setRightWidth(newWidth)
      }

      const onUp = (): void => {
        window.removeEventListener('mousemove', onMove)
        window.removeEventListener('mouseup', onUp)
      }

      window.addEventListener('mousemove', onMove)
      window.addEventListener('mouseup', onUp)
    },
    [rightWidth]
  )

  const startGitResize = useCallback(
    (e: React.MouseEvent): void => {
      e.preventDefault()
      const startY = e.clientY
      const startHeight = gitPanelHeight
      const minHeight = 120
      const maxHeight = 480

      const onMove = (ev: MouseEvent): void => {
        const newHeight = Math.max(
          minHeight,
          Math.min(maxHeight, startHeight - (ev.clientY - startY))
        )
        setGitPanelHeight(newHeight)
      }

      const onUp = (): void => {
        window.removeEventListener('mousemove', onMove)
        window.removeEventListener('mouseup', onUp)
      }

      window.addEventListener('mousemove', onMove)
      window.addEventListener('mouseup', onUp)
    },
    [gitPanelHeight]
  )

  // Load persisted theme, workspace, window state and last reading session.
  useEffect(() => {
    let cancelled = false

    const init = async (): Promise<void> => {
      try {
        const [theme, savedWorkspace, dirs] = await Promise.all([
          settingsClient.getTheme(),
          settingsClient.loadWorkspace(),
          settingsClient.listRecentDirs()
        ])
        if (cancelled) return

        if (theme === 'dark') {
          document.documentElement.classList.add('dark')
        } else {
          document.documentElement.classList.remove('dark')
        }

        setRecentDirs(dirs)

        if (savedWorkspace.length > 0) {
          loadWorkspace({ id: `${Date.now()}`, name: 'Untitled Workspace', roots: savedWorkspace })
        }
      } catch (err) {
        console.error('Failed to initialize settings:', err)
      }
    }

    void init()
    return () => {
      cancelled = true
    }
  }, [loadWorkspace])

  // Open files dispatched from the file tree, the recent-files menu, drag-and-drop
  // and the remote picker; reveal the opened file in the sidebar.
  useEffect(() => {
    const handleOpen = async (e: Event): Promise<void> => {
      const ref = (e as CustomEvent).detail as FileRef
      try {
        if (isImageRef(ref)) {
          const dataUrl = await fileSystemClient.readFileAsDataUrl(ref)
          openImageDocument(ref, dataUrl)
        } else {
          const content = await fileSystemClient.readFile(ref)
          openDocument(ref, content)
        }
        await revealDocumentInTree(ref)
      } catch (err) {
        const message = err instanceof Error ? err.message : 'Failed to open file'
        window.alert(message)
        console.error('Failed to open file:', err)
      }
    }

    window.addEventListener('file:open', handleOpen)
    return () => window.removeEventListener('file:open', handleOpen)
  }, [openDocument, openImageDocument, revealDocumentInTree])

  // Keyboard shortcuts: open folder, save (in EditorPane), settings.
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 'o') {
        e.preventDefault()
        handleOpenFolder()
      }
      if ((e.ctrlKey || e.metaKey) && e.key === ',') {
        e.preventDefault()
        setShowSettings(true)
      }
    }

    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [handleOpenFolder])

  // Drag-and-drop files from the OS file manager to open them.
  useEffect(() => {
    const handleDragOver = (e: DragEvent): void => {
      e.preventDefault()
    }

    const handleDrop = async (e: DragEvent): Promise<void> => {
      e.preventDefault()
      const files = e.dataTransfer?.files
      if (!files || files.length === 0) return

      for (const file of files) {
        const filePath = (file as unknown as { path?: string }).path
        if (!filePath) continue

        try {
          await openLocalFileByPath(filePath)
        } catch (err) {
          const message = err instanceof Error ? err.message : 'Failed to open dropped file'
          window.alert(message)
          console.error('Failed to open dropped file:', err)
        }
      }
    }

    window.addEventListener('dragover', handleDragOver)
    window.addEventListener('drop', handleDrop)
    return () => {
      window.removeEventListener('dragover', handleDragOver)
      window.removeEventListener('drop', handleDrop)
    }
  }, [openLocalFileByPath])

  // Native File menu actions.
  useEffect(() => {
    return window.electronAPI.onMenuAction((action, payload) => {
      if (action === 'open-folder') {
        const { isConnected } = useSshStore.getState()
        if (isConnected) {
          window.dispatchEvent(new CustomEvent('ssh:open-folder'))
        } else {
          void handleOpenFolder()
        }
      } else if (action === 'open-file') {
        const { isConnected } = useSshStore.getState()
        if (isConnected) {
          window.dispatchEvent(new CustomEvent('ssh:open-file'))
        } else {
          void (async () => {
            const filePath = await fileSystemClient.openFile()
            if (filePath) {
              try {
                await openLocalFileByPath(filePath)
              } catch (err) {
                const message = err instanceof Error ? err.message : 'Failed to open file'
                window.alert(message)
                console.error('Failed to open file:', err)
              }
            }
          })()
        }
      } else if (action === 'open-recent-folder' && typeof payload === 'string') {
        handleAddLocalRoot(payload)
      } else if (action === 'open-recent-file' && payload && typeof payload === 'object') {
        const file = payload as FileRef
        // Recent files can be either text or images; dispatch through the
        // same CustomEvent path the file tree uses so we don't duplicate
        // the kind-detection logic.
        window.dispatchEvent(new CustomEvent('file:open', { detail: file }))
      } else if (action === 'open-recent-ssh' && payload && typeof payload === 'object') {
        window.dispatchEvent(new CustomEvent('ssh:menu-reconnect', { detail: payload }))
      } else if (action === 'restore-session') {
        void restoreReadingSession()
      } else if (action === 'refresh-file') {
        void refreshActiveDocument()
      } else if (action === 'toggle-left-panel') {
        setLeftVisible((v) => !v)
      } else if (action === 'toggle-right-panel') {
        setRightVisible((v) => !v)
      }
    })
  }, [
    handleAddLocalRoot,
    handleOpenFolder,
    openDocument,
    openLocalFileByPath,
    refreshActiveDocument,
    restoreReadingSession
  ])

  // Close-before-save prompt.
  useEffect(() => {
    const unsubscribe = window.electronAPI.onAppPromptClose(async () => {
      // Last chance to record the open tabs and reading positions: clicking the
      // window's close button does not fire a blur event.
      await persistReadingSession()

      const hasUnsaved = documents.some((doc) => doc.modified)
      if (!hasUnsaved) {
        void window.electronAPI.invoke<void>(APP_CHANNELS.CLOSE_ALLOWED)
        return
      }

      const shouldSave = window.confirm('You have unsaved changes. Save before closing?')
      if (shouldSave) {
        window.dispatchEvent(new CustomEvent('document:save'))
      } else {
        void window.electronAPI.invoke<void>(APP_CHANNELS.CLOSE_ALLOWED)
      }
    })

    return unsubscribe
  }, [documents, persistReadingSession])

  // External file change detection.
  useEffect(() => {
    const unsubscribe = window.electronAPI.onFileChanged((ref) => {
      if (!currentDocument) return
      const changedRef = ref as FileRef
      if (changedRef.id !== currentDocument.ref.id) return

      const shouldReload = window.confirm(
        `The file "${changedRef.name}" has changed externally. Reload it?`
      )
      if (!shouldReload) return

      fileSystemClient
        .readFile(changedRef)
        .then((content) => {
          // `reloadDocument` (not `openDocument`) so the buffer is replaced
          // in the mode the user is already looking at.
          useDocumentStore.getState().reloadDocument(changedRef, content)
        })
        .catch((err) => {
          const message = err instanceof Error ? err.message : 'Failed to reload file'
          window.alert(message)
          console.error('Failed to reload file:', err)
        })
    })

    return unsubscribe
  }, [currentDocument])

  const editorMode = useUiStore((s) => s.editorMode)

  return (
    <div className="flex h-screen w-screen bg-neutral-50 text-neutral-900 dark:bg-neutral-900 dark:text-white">
      {leftVisible && (
        <>
          <aside
            className="flex flex-col border-r border-neutral-200 bg-white dark:border-neutral-700 dark:bg-neutral-900"
            style={{ width: leftWidth, minWidth: 180, maxWidth: 480 }}
          >
            {/* Nesting the tree / git panel as WorkspacePanel children keeps
                them inside SshReconnectContext: a disconnected SSH session
                then triggers the reconnect flow from any tree interaction
                (chevron, refresh) instead of failing silently. */}
            <WorkspacePanel>
              {activeRoot && !collapsedRootIds.has(activeRoot.id) && (
                <>
                  <div className="flex-1 overflow-auto">
                    <FileTree
                      root={activeRoot}
                      rootRef={{
                        id: activeRoot.id,
                        rootId: activeRoot.id,
                        type: activeRoot.type,
                        path: activeRoot.path || '',
                        name: activeRoot.name,
                        isDirectory: true
                      }}
                    />
                  </div>
                  {activeRoot.path && (
                    <>
                      <div
                        className="group flex h-1 cursor-row-resize items-center justify-center bg-neutral-100 hover:bg-blue-200 dark:bg-neutral-800 dark:hover:bg-blue-900/50"
                        onMouseDown={startGitResize}
                        title="Drag to resize"
                      >
                        <div className="h-0.5 w-8 rounded bg-neutral-300 group-hover:bg-blue-400 dark:bg-neutral-600" />
                      </div>
                      <div
                        className="overflow-hidden"
                        style={{
                          height: gitExpanded ? gitPanelHeight : 'auto',
                          minHeight: gitExpanded ? 120 : 'auto',
                          maxHeight: gitExpanded ? 480 : 'auto'
                        }}
                      >
                        <GitPanel
                          root={activeRoot}
                          expanded={gitExpanded}
                          onExpandedChange={setGitExpanded}
                        />
                      </div>
                    </>
                  )}
                </>
              )}
            </WorkspacePanel>
          </aside>
          <div
            className="group flex w-1 cursor-col-resize items-center justify-center border-r border-neutral-200 bg-neutral-100 hover:bg-blue-200 dark:border-neutral-700 dark:bg-neutral-800 dark:hover:bg-blue-900/50"
            onMouseDown={startLeftResize}
            onDoubleClick={() => setLeftVisible((v) => !v)}
            title="Drag to resize, double-click to hide"
          >
            <div className="h-8 w-0.5 rounded bg-neutral-300 group-hover:bg-blue-400 dark:bg-neutral-600" />
          </div>
        </>
      )}
      <main className="flex flex-1 flex-col overflow-hidden bg-white dark:bg-neutral-900">
        {!activeRoot && !currentDocument ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-4 text-neutral-500 dark:text-neutral-400">
            <FolderOpen size={48} />
            <p className="text-lg text-neutral-700 dark:text-neutral-200">No folder opened</p>
            <p className="text-sm">Open a folder to browse files and edit Markdown</p>
            <button
              onClick={handleOpenFolder}
              className="flex items-center gap-2 rounded bg-blue-600 px-4 py-2 text-white hover:bg-blue-700"
            >
              <FolderOpen size={18} />
              Open Folder
            </button>
            {recentDirs.length > 0 && (
              <div className="flex w-full max-w-md flex-col items-center gap-2">
                <p className="text-xs font-semibold uppercase tracking-wider text-neutral-400 dark:text-neutral-500">
                  Open Recent Folder
                </p>
                <div className="flex flex-wrap justify-center gap-2">
                  {recentDirs.map((dir) => (
                    <button
                      key={dir}
                      onClick={() => addLocalRoot(dir)}
                      className="max-w-xs truncate rounded border border-neutral-200 bg-white px-3 py-1.5 text-xs text-neutral-700 hover:bg-neutral-50 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                      title={dir}
                    >
                      {dir}
                    </button>
                  ))}
                </div>
              </div>
            )}
            <p className="text-xs text-neutral-500 dark:text-neutral-500">or press Ctrl+O</p>
          </div>
        ) : (
          <EditorPane />
        )}
      </main>
      {currentDocument?.kind === 'markdown' && editorMode !== 'diff' && rightVisible && (
        <>
          <div
            className="group flex w-1 cursor-col-resize items-center justify-center border-l border-neutral-200 bg-neutral-100 hover:bg-blue-200 dark:border-neutral-700 dark:bg-neutral-800 dark:hover:bg-blue-900/50"
            onMouseDown={startRightResize}
            onDoubleClick={() => setRightVisible((v) => !v)}
            title="Drag to resize, double-click to hide"
          >
            <div className="h-8 w-0.5 rounded bg-neutral-300 group-hover:bg-blue-400 dark:bg-neutral-600" />
          </div>
          <aside
            className="flex flex-col border-l border-neutral-200 bg-white dark:border-neutral-700 dark:bg-neutral-900"
            style={{ width: rightWidth, minWidth: 180, maxWidth: 480 }}
          >
            <TocPanel
              key={`${currentDocument.ref.id}:${currentDocument.revision}:${editorMode}`}
              source={editorMode === 'source' ? currentDocument.rawContent : currentDocument.content}
              mode={editorMode}
            />
          </aside>
        </>
      )}
      {showSettings && <SettingsModal onClose={() => setShowSettings(false)} />}
    </div>
  )
}

export default App
