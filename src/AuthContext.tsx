import { createContext, useContext, useState, type ReactNode } from "react";
import { userAuthenticate, userSignOut, type UserDto } from "./api/tauri";

interface AuthContextType {
  currentUser: UserDto | null;
  isAuthenticated: boolean;
  /** Admin only. Full run of the place, including other admins. */
  isManager: boolean;
  /** Supervisor only, kept separate so screens can grant the parts they should see. */
  isSupervisor: boolean;
  /** Admin or supervisor: may open the staff screen and manage non-admin accounts. */
  canManageStaff: boolean;
  login: (username: string, pin: string) => Promise<UserDto>;
  logout: () => void;
  setCurrentUser: (user: UserDto | null) => void;
}

const AuthContext = createContext<AuthContextType | undefined>(undefined);

const AUTH_STORAGE_KEY = "gym_app_current_user";

export function AuthProvider({ children }: { children: ReactNode }) {
  const [currentUser, setCurrentUserState] = useState<UserDto | null>(() => {
    try {
      const saved = sessionStorage.getItem(AUTH_STORAGE_KEY);
      return saved ? JSON.parse(saved) : null;
    } catch {
      return null;
    }
  });

  const setCurrentUser = (user: UserDto | null) => {
    setCurrentUserState(user);
    try {
      if (user) {
        sessionStorage.setItem(AUTH_STORAGE_KEY, JSON.stringify(user));
      } else {
        sessionStorage.removeItem(AUTH_STORAGE_KEY);
      }
    } catch {}
  };

  const login = async (username: string, pin: string): Promise<UserDto> => {
    const user = await userAuthenticate({ username, pin });
    setCurrentUser(user);
    return user;
  };

  const logout = () => {
    setCurrentUser(null);
    // Tell the backend too, or its guards keep honouring the role of whoever was
    // last at the till.
    void userSignOut().catch(() => {
      /* clearing the local session is what locks the screen; this is the backend half */
    });
  };

  const isAuthenticated = currentUser !== null;
  const isManager = currentUser?.role === "admin";
  const isSupervisor = currentUser?.role === "supervisor";
  const canManageStaff = isManager || isSupervisor;

  return (
    <AuthContext.Provider
      value={{
        currentUser,
        isAuthenticated,
        isManager,
        isSupervisor,
        canManageStaff,
        login,
        logout,
        setCurrentUser,
      }}
    >
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const context = useContext(AuthContext);
  if (!context) {
    throw new Error("useAuth must be used within an AuthProvider");
  }
  return context;
}
