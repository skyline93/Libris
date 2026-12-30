import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, type BookFilters, type ReadingStatus } from "./client";

export function useClientConfig() {
  return useQuery({ queryKey: ["config"], queryFn: api.config });
}

export function useBooks(filters: BookFilters = {}) {
  return useQuery({
    queryKey: ["books", filters],
    queryFn: () => api.books(filters),
  });
}

export function useBook(id: string | undefined) {
  return useQuery({
    queryKey: ["book", id],
    queryFn: () => api.book(id ?? ""),
    enabled: Boolean(id),
  });
}

export function useProgress(id: string | undefined) {
  return useQuery({
    queryKey: ["progress", id],
    queryFn: () => api.progress(id ?? ""),
    enabled: Boolean(id),
  });
}

export function useImportBook() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.importBook,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["books"] }),
  });
}

export function useDeleteBook() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.deleteBook,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["books"] }),
  });
}

export function useUpdateBook() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, status }: { id: string; status: ReadingStatus }) =>
      api.updateBook(id, { status }),
    onSuccess: (_book, { id }) => {
      void queryClient.invalidateQueries({ queryKey: ["books"] });
      void queryClient.invalidateQueries({ queryKey: ["book", id] });
    },
  });
}

export function useCollections() {
  return useQuery({ queryKey: ["collections"], queryFn: api.collections });
}

function useCollectionMutation<TVariables>(
  mutationFn: (variables: TVariables) => Promise<unknown>,
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["collections"] });
      void queryClient.invalidateQueries({ queryKey: ["books"] });
    },
  });
}

export function useCreateCollection() {
  return useCollectionMutation((name: string) => api.createCollection(name));
}

export function useRenameCollection() {
  return useCollectionMutation(({ id, name }: { id: string; name: string }) =>
    api.renameCollection(id, name),
  );
}

export function useDeleteCollection() {
  return useCollectionMutation((id: string) => api.deleteCollection(id));
}

export function useToggleCollectionBook() {
  return useCollectionMutation(
    ({
      collectionId,
      bookId,
      member,
    }: {
      collectionId: string;
      bookId: string;
      member: boolean;
    }) =>
      member
        ? api.addToCollection(collectionId, bookId)
        : api.removeFromCollection(collectionId, bookId),
  );
}

export function useSearch(query: string) {
  return useQuery({
    queryKey: ["search", query],
    queryFn: () => api.search(query),
    enabled: query.length > 0,
  });
}

export function useSettings() {
  return useQuery({ queryKey: ["settings"], queryFn: api.settings });
}

export function useSaveSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.saveSettings,
    onSuccess: (settings) => {
      queryClient.setQueryData(["settings"], settings);
      void queryClient.invalidateQueries({ queryKey: ["stats"] });
    },
  });
}

export function useReadingStats(from: string, to: string) {
  return useQuery({
    queryKey: ["stats", from, to],
    queryFn: () => api.stats(from, to),
  });
}
